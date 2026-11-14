#!/usr/bin/env python3
"""Offline local SBF driver; transaction decoding belongs to the official binding.
No network, signing key, RPC configuration or production transaction builder.
Usage: python run-local-svm.py ENGINE_DIR BANK_JSON VARIANTS_JSON NEW_OUTPUT
"""
import base64
import hashlib
import importlib.metadata
import json
import pathlib
import sys
import time

assert len(sys.argv) == 5
engine, bank_path, variants_path, output = map(pathlib.Path, sys.argv[1:])
assert not output.exists()
sys.path.insert(0, str(engine))
assert importlib.metadata.version("solders") == "0.29.0"
from solders.account import Account
from solders.clock import Clock
from solders.litesvm import LiteSVM
from solders.pubkey import Pubkey
from solders.rent import Rent
from solders.transaction import VersionedTransaction
from solders.transaction_metadata import SimulatedTransactionInfo

assert bank_path.stat().st_size <= 96 * 1024 * 1024
assert variants_path.stat().st_size <= 128 * 1024
bank = json.loads(bank_path.read_text())
variants = json.loads(variants_path.read_text())["rows"]
assert bank["atomic_snapshot"] and not bank["historical_prestate"] and len(variants) <= 8
accounts = {a["address"]: a["value"] for a in bank["accounts"]}
svm = LiteSVM().with_sigverify(False).with_blockhash_check(False).with_transaction_history(0)
images = []
for image, pin in zip(bank["programs"], bank["fixed_images_checked"], strict=True):
    raw = base64.b64decode(accounts[image["programdata"] or image["program"]]["data"][0])
    code = raw[45:] if image["programdata"] else raw
    assert code.startswith(b"\x7fELF") and hashlib.sha256(code).hexdigest() == pin["code_sha256"]
    svm.add_program(Pubkey.from_string(image["program"]), code)
    images.append(pin)
for executable in (False, True):
    for key, value in accounts.items():
        if value and value["executable"] == executable:
            svm.set_account(Pubkey.from_string(key), Account(value["lamports"], base64.b64decode(value["data"][0]), Pubkey.from_string(value["owner"]), value["executable"], value["rentEpoch"]))
svm.set_clock(Clock.from_bytes(base64.b64decode(accounts["SysvarC1ock11111111111111111111111111111111"]["data"][0])))
svm.set_rent(Rent.from_bytes(base64.b64decode(accounts["SysvarRent111111111111111111111111111111111"]["data"][0])))
# Local fixture funding only. No mutation of any remote account or saved bank.
payer = bank["target"]["keys"][0]
key = Pubkey.from_string(payer)
old = svm.get_account(key)
assert old and str(old.owner) == "11111111111111111111111111111111"
svm.set_account(key, Account(max(old.lamports, 50_000_000_000), old.data, old.owner, old.executable, old.rent_epoch))
modifications = ["local payer funded to at least50SOL"]
# Explicit isolated Stbot sell fixtures may fund the public input token account.
# This does not alter pool pricing state or use a real wallet/signature.
if bank.get("local_token_funding"):
    funding = bank["local_token_funding"]
    target = bank["target"]["instructions"][3]
    assert target["program"] == "pAMMBay6oceH9fJKBRHGP5D4bD4sWpmSwMn52FMfXEA"
    assert funding["address"] == target["accounts"][5]
    account_key = Pubkey.from_string(funding["address"])
    value = svm.get_account(account_key)
    assert value and str(value.owner) in ("TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA", "TokenzQdBNbLqP5VEhdkAS6EPFLC1PHnBqCXEpPxuEb")
    raw = bytearray(value.data)
    assert len(raw) >= 165 and Pubkey.from_bytes(bytes(raw[:32])) == Pubkey.from_string(target["accounts"][3])
    assert Pubkey.from_bytes(bytes(raw[32:64])) == Pubkey.from_string(payer)
    raw[64:72] = max(int.from_bytes(raw[64:72], "little"), funding["amount"]).to_bytes(8, "little")
    svm.set_account(account_key, Account(value.lamports, bytes(raw), value.owner, value.executable, value.rent_epoch))
    modifications.append("explicit local public input token funding; pool cohort unchanged")

def state_hash():
    result = hashlib.sha256()
    for key in sorted(accounts):
        value = svm.get_account(Pubkey.from_string(key))
        result.update(key.encode())
        result.update(bytes(value) if value else b"absent")
    return result.hexdigest()

before = state_hash()
rows = []
for variant in variants:
    started = time.monotonic()
    tx = VersionedTransaction.from_bytes(base64.b64decode(variant["transaction_base64"]))
    outcome = svm.simulate_transaction(tx)
    ok = isinstance(outcome, SimulatedTransactionInfo)
    meta = outcome.meta()
    row = {"scenario": variant["scenario"], "declared_amount": variant["amount"], "success": ok, "error": None if ok else str(outcome.err()), "logs": meta.logs(), "compute_units": meta.compute_units_consumed(), "simulated_fee_not_paid": meta.fee(), "context_slot": bank["context_slot"], "prestate_hash": before, "state_unchanged": state_hash() == before, "elapsed_ms": round((time.monotonic()-started)*1000, 3)}
    if ok:
        row["post_accounts"] = [{"address": str(key), "lamports": value.lamports, "owner": str(value.owner), "data_base64": base64.b64encode(value.data).decode()} for key, value in outcome.post_accounts()]
    rows.append(row)
    print(json.dumps({k: v for k, v in row.items() if k not in ("logs", "post_accounts")}), flush=True)
result = {"offline_only": True, "historical_prestate_replay": False, "signature_checks": False, "blockhash_checks": False, "original_message_version_preserved": True, "local_modifications": modifications, "programs": images, "rows": rows}
with output.open("x") as stream:
    json.dump(result, stream, indent=2)
    stream.write("\n")
