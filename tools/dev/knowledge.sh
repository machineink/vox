#!/usr/bin/env bash
# Look after the knowledge base in knowledge/ (an AI-XF Level 3 bundle, made with akb).
# Why: akb writes and checks single notes; this keeps the files built from them (vocabularies,
# indexes, ontology exports, the manifest) in step, and adds the checks that need this repository.
#
#   tools/dev/knowledge.sh install      build and install akb at the commit in tools/dev/akb.rev
#   tools/dev/knowledge.sh refresh      rebuild the generated files; run it after changing any note
#   tools/dev/knowledge.sh check        what CI runs: no errors or warnings, Level 3, every type mapped,
#                                       links that fit the ontology, generated files up to date
#   tools/dev/knowledge.sh for <path>   the notes that cite a file or anything in a folder
#
# A note past its review date and a cited file that has since moved are printed as warnings and do not
# fail the check: neither is the fault of the pull request that meets them.
# AKB=<path> uses another akb. Needs jq and git.
set -euo pipefail
cd "$(dirname "$0")/../.."
K=knowledge
AKB=${AKB:-akb}

need() { command -v "$1" >/dev/null || { echo "$1 is not installed${2:+ ($2)}" >&2; exit 1; }; }

# One row per result: the named variables, tab-separated.
query() { # <bundle> <sparql> <var>...
  local bundle=$1 q=$2; shift 2
  "$AKB" sparql "$bundle" "$q" --with-ontologies |
    jq -r --args '.results.bindings[] | [.[$ARGS.positional[]].value // ""] | @tsv' "$@"
}

refresh() { # <bundle>
  local b=$1
  # Importing stamps a date, so only do it when the ontology really changed.
  cmp -s "$b/ontology/vox.ttl" "$b/.okf/ontologies/vox.ttl" ||
    "$AKB" ontology import "$b" "$b/ontology/vox.ttl" --prefix vox >/dev/null
  "$AKB" ontology export "$b" --format owl > "$b/ontology/types.owl.ttl"
  "$AKB" ontology export "$b" --format skos > "$b/ontology/tags.skos.ttl"
  "$AKB" aixf vocab "$b" --write >/dev/null
  "$AKB" index "$b" >/dev/null
  "$AKB" aixf level "$b" --write-manifest >/dev/null
}

# Repository paths the notes cite, as "<note>\t<path>".
cited() {
  query "$K" 'SELECT ?id ?r WHERE { ?c okf:conceptId ?id ; okf:sources ?s . ?s okf:resource ?r }' id r |
    sed -nE 's,^([^\t]+)\thttps://github.com/machineink/vox/(blob|tree)/[0-9a-f]+/([^#]+).*,\1\t\3,p' | sort -u
}

check() {
  local bad=0 report out tmp
  # 1. OKF, AI-XF, LinkML and SHACL.
  report=$("$AKB" validate "$K" --aixf --linkml aixf --shacl --exit-zero)
  jq -r '.findings[] | select(.severity != "INFO") | "\(.severity) \(.path): \(.message)"' <<<"$report"
  jq -e '[.findings[] | select(.severity != "INFO" and .rule != "okf/lifecycle/stale")] == []' <<<"$report" >/dev/null ||
    { echo "FAIL: akb validate found problems"; bad=1; }
  # 2. The conformance level and the ontology.
  "$AKB" aixf level "$K" | jq -e '.report.level == 3' >/dev/null || { echo "FAIL: below AI-XF Level 3"; bad=1; }
  out=$("$AKB" ontology check "$K") || { echo "FAIL: akb ontology check"; bad=1; }
  jq -e '.coverage.coverage_pct == 100 and .findings == []' <<<"$out" >/dev/null ||
    { echo "FAIL: a type is not mapped to a class"; bad=1; }
  # 3. Links must fit the ontology: a known relation, over the right AI-XF one, between the right classes.
  local names='BIND(IRI(CONCAT("https://vox.fail/ns#", REPLACE(REPLACE(REPLACE(?rel, "-in$", "In"), "-to$", "To"), "-", ""))) AS ?p)'
  local link="?s okf:conceptId ?from ; aixf:links ?l . ?l okfx:x-vox-rel ?rel ; aixf:rel ?core ; aixf:to ?to . $names"
  out=$(query "$K" "SELECT ?from ?rel ?to WHERE { $link FILTER NOT EXISTS { ?p rdfs:subPropertyOf ?sup . FILTER(STR(?sup) = CONCAT(STR(aixfrel:), ?core)) } }" from rel to
    query "$K" "SELECT ?from ?rel ?to WHERE { $link ?p rdfs:domain ?d . FILTER NOT EXISTS { ?s a/rdfs:subClassOf* ?d } }" from rel to
    query "$K" "SELECT ?from ?rel ?to WHERE { $link ?p rdfs:range ?d . ?t okf:id ?to . FILTER NOT EXISTS { ?t a/rdfs:subClassOf* ?d } }" from rel to)
  [[ -z $out ]] || { echo "$out"; echo "FAIL: links that do not fit ontology/vox.ttl"; bad=1; }
  # 4. A decision, system or milestone says how far it has got; a risk says how bad it is.
  out=$(query "$K" 'SELECT ?id WHERE { ?c okf:conceptId ?id ; okf:conceptType ?t . FILTER(?t IN ("Decision", "System", "Game System", "Milestone")) FILTER NOT EXISTS { ?c okfx:x-vox-state ?v . FILTER(?v IN ("proposed", "accepted", "partly-built", "built", "superseded", "archived")) } }' id
    query "$K" 'SELECT ?id WHERE { ?c okf:conceptId ?id ; okf:conceptType "Risk" . FILTER NOT EXISTS { ?c okfx:x-vox-severity ?v . FILTER(?v IN ("high", "medium", "low")) } }' id)
  [[ -z $out ]] || { echo "$out"; echo "FAIL: notes without x-vox-state or x-vox-severity"; bad=1; }
  # 5. The generated files match the notes.
  tmp=$(mktemp -d); cp -r "$K" "$tmp/k"; refresh "$tmp/k"
  diff -rq "$K" "$tmp/k" || { echo "FAIL: generated files are out of date; run tools/dev/knowledge.sh refresh"; bad=1; }
  rm -rf "$tmp"
  # 6. Cited files that are gone. The citation still opens (it names a commit), but the note needs a look.
  # Notes cite the previous knowledge base (before akb) at its last commit, so knowledge/ is left out.
  while IFS=$'\t' read -r note path; do
    [[ $path == knowledge/* || -e $path ]] || echo "WARN $note: cites $path, which is no longer in the repository"
  done < <(cited)
  [[ $bad == 0 ]] && echo "knowledge ok: $("$AKB" describe "$K" | jq .concepts) notes"
  return $bad
}

case ${1:-} in
  install)
    need cargo "https://rustup.rs"
    cargo install --git https://github.com/machineink/akb --rev "$(cat tools/dev/akb.rev)" --locked akb "${@:2}" ;;
  refresh) need "$AKB" "run tools/dev/knowledge.sh install"; refresh "$K" ;;
  check) need "$AKB" "run tools/dev/knowledge.sh install"; need jq; check ;;
  for)
    need "$AKB" "run tools/dev/knowledge.sh install"; need jq
    p=${2:?a path}; p=${p%/}
    cited | awk -F'\t' -v p="$p" '$2 == p || index($2, p "/") == 1 || index(p, $2 "/") == 1 { print $1 }' | sort -u ;;
  *) sed -n '2,17p' "$0" | sed 's/^# \{0,1\}//'; exit 2 ;;
esac
