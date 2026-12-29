"""Builds the demo page in out/site: the page itself, plus data.js holding the VM, the demos and their source."""
import base64, json, pathlib, shutil
web, out = pathlib.Path('web'), pathlib.Path('out/site')
out.mkdir(parents=True, exist_ok=True)
for f in ('index.html', 'mjvm.js'):
    shutil.copy(web / f, out)
base64_of = lambda f: base64.b64encode(pathlib.Path(f).read_bytes()).decode()
sources = {f.stem: f.read_text() for f in (web / 'demos').glob('*.java')}
(out / 'data.js').write_text(
    f'const WASM="{base64_of("out/mjvm.wasm")}";\nconst DEMOS="{base64_of("out/demos.bin")}";\nconst SRC={json.dumps(sources, ensure_ascii=False)};\n')
