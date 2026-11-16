#!/usr/bin/env python3
"""Offline fixed-image OKX controls, not a runtime quote service or parser.
ENGINE_DIR BANK_JSON IMAGE_PINS_JSON VARIANTS_JSON NEW_RESULTS_JSON
No network/configuration/wallet loading, account creation on chain, or sending.
"""
import base64
import hashlib
import importlib.metadata
import json
import pathlib
import sys
import time

assert len(sys.argv) == 6
engine, bank_file, pins_file, variants_file, output = map(pathlib.Path, sys.argv[1:])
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

assert bank_file.stat().st_size <= 96 * 1024 * 1024
assert pins_file.stat().st_size <= 8192 and variants_file.stat().st_size <= 128 * 1024
bank = json.loads(bank_file.read_text())
pins = json.loads(pins_file.read_text())
variants = json.loads(variants_file.read_text())["rows"]
assert bank["atomic_snapshot"] and not bank["historical_prestate"]
assert len(variants) == 7 and len(pins) == len(bank["programs"]) == 9
accounts = {a["address"]: a["value"] for a in bank["accounts"]}
assert len(accounts) <= 100
target = bank["target"]
assert target["signature"] == "2y11dLEF7yozWj3BM2Xt8x8FE5qRWMXYLhqr5gkBW1xhCijn4sr1va5tXgTSQ3ifCiyjcJZrAKo5ewWywvSwZRo3"
roles = target["instructions"][2]["accounts"]
assert len(roles) == 83
clock_data = base64.b64decode(accounts["SysvarC1ock11111111111111111111111111111111"]["data"][0])


def make_bank():
    svm = LiteSVM().with_sigverify(False).with_blockhash_check(False).with_transaction_history(0)
    for image, pin in zip(bank["programs"], pins, strict=True):
        assert image["program"] == pin["program"]
        raw = base64.b64decode(accounts[image["programdata"] or image["program"]]["data"][0])
        code = raw[45:] if image["programdata"] else raw
        assert code.startswith(b"\x7fELF") and hashlib.sha256(code).hexdigest() == pin["code_sha256"]
        if image["programdata"]:
            assert int.from_bytes(raw[4:12], "little") == pin["deployment_slot"]
        svm.add_program(Pubkey.from_string(image["program"]), code)
    for executable in (False, True):
        for key, value in accounts.items():
            if value and value["executable"] == executable:
                svm.set_account(Pubkey.from_string(key), Account(value["lamports"], base64.b64decode(value["data"][0]), Pubkey.from_string(value["owner"]), executable, value["rentEpoch"]))
    svm.set_clock(Clock.from_bytes(clock_data))
    svm.set_rent(Rent.from_bytes(base64.b64decode(accounts["SysvarRent111111111111111111111111111111111"]["data"][0])))
    # Public foreign signer funding in this local bank only; no key material.
    for key in target["keys"][:2]:
        pub = Pubkey.from_string(key)
        old = svm.get_account(pub) or Account(0, b"", Pubkey.default())
        assert str(old.owner) == "11111111111111111111111111111111" and not old.data
        svm.set_account(pub, Account(50_000_000_000, old.data, old.owner, old.executable, old.rent_epoch))
    set_token_amount(svm, roles[1], 100_000_000_000, roles[3], roles[0])
    return svm


def set_token_amount(svm, address, amount, mint, owner=None):
    key = Pubkey.from_string(address)
    old = svm.get_account(key)
    assert old and str(old.owner) == "TokenkegQfeZyiNwAJbNbGKPFXCWuBvf9Ss623VQ5DA"
    data = bytearray(old.data)
    assert len(data) == 165 and str(Pubkey.from_bytes(bytes(data[:32]))) == mint
    if owner is not None:
        assert str(Pubkey.from_bytes(bytes(data[32:64]))) == owner
    previous = int.from_bytes(data[64:72], "little")
    data[64:72] = amount.to_bytes(8, "little")
    lamports = old.lamports + amount - previous if mint == "So11111111111111111111111111111111111111112" else old.lamports
    assert lamports >= 0
    svm.set_account(key, Account(lamports, bytes(data), old.owner, old.executable, old.rent_epoch))


def state_hash(svm):
    result = hashlib.sha256()
    for key in sorted(accounts):
        value = svm.get_account(Pubkey.from_string(key))
        result.update(key.encode())
        result.update(bytes(value) if value else b"absent")
    return result.hexdigest()


cases = [(variant, "none") for variant in variants]
cases.extend((dict(variants[0], scenario=name), name) for name in ("upstream-clock-plus100slots", "kipseli-wsol-vault-empty", "authority-wsol-plus1sol"))
rows = []
for variant, control in cases:
    svm = make_bank()
    if control == "upstream-clock-plus100slots":
        clock = Clock.from_bytes(clock_data)
        clock.slot += 100
        svm.set_clock(clock)
    elif control == "kipseli-wsol-vault-empty":
        set_token_amount(svm, roles[21], 0, roles[23])
    elif control == "authority-wsol-plus1sol":
        old = svm.get_account(Pubkey.from_string(roles[19]))
        set_token_amount(svm, roles[19], int.from_bytes(old.data[64:72], "little") + 1_000_000_000, roles[23], roles[7])
    before = state_hash(svm)
    started = time.monotonic()
    outcome = svm.simulate_transaction(VersionedTransaction.from_bytes(base64.b64decode(variant["transaction_base64"])))
    meta = outcome.meta()
    ok = isinstance(outcome, SimulatedTransactionInfo)
    row = {"scenario": variant["scenario"], "bank_control": control, "success": ok, "error": None if ok else str(outcome.err()), "context_slot": bank["context_slot"], "timestamp": svm.get_clock().unix_timestamp, "prestate_hash": before, "state_unchanged": state_hash(svm) == before, "logs": meta.logs(), "compute_units": meta.compute_units_consumed(), "simulated_fee_not_paid": meta.fee(), "elapsed_ms": (time.monotonic() - started) * 1000}
    row["inner_instructions"] = [[{"program_id_index": inner.instruction().program_id_index, "data": list(inner.instruction().data), "stack_height": inner.stack_height()} for inner in group] for group in meta.inner_instructions()]
    rows.append(row)
    print(json.dumps({k: v for k, v in row.items() if k not in ("logs", "inner_instructions", "prestate_hash")}), flush=True)
with output.open("x") as stream:
    json.dump({"offline_only": True, "historical_prestate_replay": False, "signature_checks": False, "blockhash_checks": False, "local_modifications": ["foreign public signers funded locally", "public user USDC source funded locally", "explicit state controls labelled per row"], "programs": pins, "rows": rows}, stream, indent=2)
    stream.write("\n")
