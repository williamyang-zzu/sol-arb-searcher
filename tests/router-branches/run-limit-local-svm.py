#!/usr/bin/env python3
"""Offline fixed-SBF order creation and Pump component controls; no RPC/wallet.

Usage: ENGINE_DIR BANK_JSON VARIANTS_JSON NEW_OUTPUT
The Rust fixture/oracle owns message decoding and numerical expectations.
"""
import base64
import hashlib
import importlib.metadata
import json
from pathlib import Path
import sys

assert len(sys.argv) == 5
engine, bank_path, variants_path, output = map(Path, sys.argv[1:])
assert not output.exists()
sys.path.insert(0, str(engine))
assert importlib.metadata.version("solders") == "0.29.0"
from solders.account import Account
from solders.clock import Clock
from solders.hash import Hash
from solders.instruction import AccountMeta, Instruction
from solders.litesvm import LiteSVM
from solders.message import Message
from solders.pubkey import Pubkey
from solders.rent import Rent
from solders.signature import Signature
from solders.transaction import VersionedTransaction
from solders.transaction_metadata import SimulatedTransactionInfo

assert bank_path.stat().st_size <= 96 * 1024 * 1024
assert variants_path.stat().st_size <= 128 * 1024
bank = json.loads(bank_path.read_text())
assert bank["atomic_snapshot"] and not bank["historical_prestate"]
accounts = {a["address"]: a["value"] for a in bank["accounts"]}
svm = LiteSVM().with_sigverify(False).with_blockhash_check(False).with_transaction_history(0)
assert len(bank["programs"]) == len(bank["fixed_images_checked"]) == 9
for image, pin in zip(bank["programs"], bank["fixed_images_checked"], strict=True):
    assert image["program"] == pin["program"]
    raw = base64.b64decode(accounts[image["programdata"] or image["program"]]["data"][0])
    code = raw[45:] if image["programdata"] else raw
    assert code.startswith(b"\x7fELF") and hashlib.sha256(code).hexdigest() == pin["code_sha256"]
    svm.add_program(Pubkey.from_string(image["program"]), code)
for executable in (False, True):
    for key, value in accounts.items():
        if value and value["executable"] == executable:
            svm.set_account(Pubkey.from_string(key), Account(value["lamports"], base64.b64decode(value["data"][0]), Pubkey.from_string(value["owner"]), executable, value["rentEpoch"]))
svm.set_clock(Clock.from_bytes(base64.b64decode(accounts["SysvarC1ock11111111111111111111111111111111"]["data"][0])))
svm.set_rent(Rent.from_bytes(base64.b64decode(accounts["SysvarRent111111111111111111111111111111111"]["data"][0])))

fixture_path = Path(__file__).resolve().parents[2] / "crates/protocol-adapters/fixtures/pump-limit-original.json"
fixture = json.loads(fixture_path.read_text())
create = fixture["local_creation_instruction"]
root = bank["target"]["instructions"][1]
assert root == fixture["original"]["instructions"][1]
for key in create["accounts"][:2]:
    pk = Pubkey.from_string(key)
    value = svm.get_account(pk)
    assert value and value.owner == Pubkey.default() and not value.executable
    svm.set_account(pk, Account(50_000_000_000, value.data, value.owner, False, value.rent_epoch))
source = Pubkey.from_string(create["accounts"][9])
value = svm.get_account(source)
assert value and str(value.owner) == root["accounts"][14]
assert str(Pubkey.from_bytes(value.data[:32])) == root["accounts"][2]
assert str(Pubkey.from_bytes(value.data[32:64])) == root["accounts"][1]
raw = bytearray(value.data)
raw[64:72] = (9_000_104_175_673).to_bytes(8, "little")
svm.set_account(source, Account(value.lamports, bytes(raw), value.owner, False, value.rent_epoch))
ix = Instruction(Pubkey.from_string(create["program"]), bytes(create["data"]), [AccountMeta(Pubkey.from_string(key), signer, writable) for key, signer, writable in zip(create["accounts"], create["signer"], create["writable"], strict=True)])
message = Message.new_with_blockhash([ix], Pubkey.from_string(create["accounts"][1]), Hash.default())
creation = svm.simulate_transaction(VersionedTransaction.populate(message, [Signature.default()] * message.header.num_required_signatures))
assert isinstance(creation, SimulatedTransactionInfo), "local fixed-Program order creation must succeed"
created = creation.post_accounts()
for key, value in created:
    svm.set_account(key, value)
escrow_key = Pubkey.from_string(root["accounts"][8])
escrow = svm.get_account(escrow_key)
assert escrow and len(escrow.data) >= 165

def state_hash():
    result = hashlib.sha256()
    for key in sorted(set(accounts) | {str(k) for k, _ in created}):
        value = svm.get_account(Pubkey.from_string(key))
        result.update(key.encode())
        result.update(bytes(value) if value else b"absent")
    return result.hexdigest()

cases = json.loads(variants_path.read_text())["rows"]
assert len(cases) == 5
cases.append(dict(cases[-1], scenario="route-over-order-balance-ample", source_balance=12_000_000_000_000))
cases.extend([dict(cases[0], scenario="source-balance-below-route", source_balance=1_000_000_000), dict(cases[0], scenario="source-balance-above-route", source_balance=10_000_000_000_000)])
rows = []
for case in cases:
    raw = bytearray(escrow.data)
    balance = case.get("source_balance", 9_000_104_175_673)
    raw[64:72] = balance.to_bytes(8, "little")
    svm.set_account(escrow_key, Account(escrow.lamports, bytes(raw), escrow.owner, False, escrow.rent_epoch))
    before = state_hash()
    outcome = svm.simulate_transaction(VersionedTransaction.from_bytes(base64.b64decode(case["transaction_base64"])))
    success = isinstance(outcome, SimulatedTransactionInfo)
    meta = outcome.meta()
    assert state_hash() == before
    row = dict(case, success=success, error=None if success else str(outcome.err()), logs=meta.logs(), compute_units=meta.compute_units_consumed(), state_unchanged=True, source_balance=balance, prestate_hash=before)
    rows.append(row)
    print(json.dumps({k: row[k] for k in ("scenario", "success", "error", "state_unchanged", "compute_units")}))
result = {"offline_only": True, "historical_prestate_replay": False, "context_slot": bank["context_slot"], "local_program_recreated_order": True, "local_payer_input_funding": True, "creation_logs": creation.meta().logs(), "rows": rows}
with output.open("x") as stream:
    json.dump(result, stream, indent=2)
    stream.write("\n")
