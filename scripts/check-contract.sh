#!/usr/bin/env bash
# Type checks real Rust command results against the interface types.
# Each tool may write its own `ui/contract.<tool>.gen.ts`; every such file is checked too.
set -euo pipefail
cd "$(dirname "$0")/.."
out="ui/contract.gen.ts"
docs_out="ui/contract.docs.gen.ts"
trap 'rm -f ui/contract.gen.ts ui/contract.*.gen.ts' EXIT
KH_CONTRACT_OUT="$PWD/$out" KH_CONTRACT_OUT_DOCS="$PWD/$docs_out" cargo test -q -p kh-service contract_tests
test -s "$out"
test -s "$docs_out"
for file in ui/contract.gen.ts ui/contract.*.gen.ts; do
  pnpm exec tsc --noEmit --strict --target ES2022 --module ES2022 --lib ES2022,DOM "$file"
done
echo "Interface types match the command results."
