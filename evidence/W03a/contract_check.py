"""Validate tp-domain JSON output against W01 schemas + check_variants_result.

Run from repo root:
  cargo run -q -p tp-domain --example dump_json -- fixtures/nyc/v1 evidence/W03a/json
  (cd contracts && uv run python ../evidence/W03a/contract_check.py ../evidence/W03a/json)
"""
import json, sys
from pathlib import Path
sys.path.insert(0, str(Path.cwd()))
import validate as v

schemas, registry = v.load_schemas()
out_dir = Path(sys.argv[1])
fails = 0
for p in sorted(out_dir.glob("*.json")):
    doc = json.loads(p.read_text())
    name = "variants-result" if p.name.startswith("variants-result") else "policy-answer"
    errs = [e.message for e in v.validator_for(name, schemas, registry).iter_errors(doc)]
    if name == "variants-result":
        errs += [f"{e['code']}: {e['message']}" for e in v.check_variants_result(doc)]
    status = "PASS" if not errs else "FAIL"
    fails += bool(errs)
    print(f"{status} {p.name} ({name})")
    for e in errs:
        print("   ", e)
print(f"{fails} failing document(s)")
sys.exit(1 if fails else 0)
