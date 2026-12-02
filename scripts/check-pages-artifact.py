"""Check the clean Pages build against navigation, theme assets and lab inputs."""
import json
from pathlib import Path
from urllib.parse import unquote

from mkdocs.config import load_config
from mkdocs.structure.files import File


def pages(items):
    for item in items:
        if isinstance(item, str):
            yield item
        else:
            for value in item.values():
                yield from pages(value if isinstance(value, list) else [value])


config = load_config()
site = Path(config.site_dir)
routes = {
    File(src, config.docs_dir, config.site_dir, config.use_directory_urls).dest_uri
    for src in pages(config.nav)
}
runtime = {
    "overrides/fixtures/snapshot-replay.txt",
    "CNAME", "overrides/css/extra.css",
    "overrides/js/tosumu-inspection-island.js",
    "overrides/js/tosumu-inspection-island-contract.js",
    "overrides/js/inspection-wasm/tosumu_inspection_wasm.js",
    "overrides/js/inspection-wasm/tosumu_inspection_wasm_bg.wasm",
}
for fixture in (
    "inspection-header-fixture-v1.tosumu", "inspection-populated-fixture-v1.tosumu",
    "inspection-invalid-magic-v1.bin", "inspection-truncated-v1.bin",
    "inspection-newer-format-v1.bin",
):
    runtime.add("overrides/fixtures/" + fixture)

expected = routes | runtime | {"404.html", "sitemap.xml", "sitemap.xml.gz", "search/search_index.json"}
actual = {f.relative_to(site).as_posix() for f in site.rglob("*") if f.is_file()}
extras = {
    f for f in actual - expected
    if not (f.startswith("assets/") and any((Path(d) / f).is_file() for d in config.theme.dirs))
}
bad = sorted(extras | (expected - actual))
for entry in json.loads((site / "search/search_index.json").read_text(encoding="utf-8"))["docs"]:
    url = unquote(entry["location"].split("#")[0])
    if (url + "index.html" if not url or url.endswith("/") else url) not in routes:
        bad.append("search: " + url)
if bad:
    raise SystemExit("Unexpected or missing publication files/routes:\n" + "\n".join(sorted(set(bad))))
print(f"Pages artifact verified: {len(routes)} navigation pages, {len(actual)} files")
