#!/usr/bin/env python3
"""Build the single-file tool: src/customizer.template.html + src/patch-data.json -> dist/T90ABC_Customizer.html"""
import json, pathlib
root = pathlib.Path(__file__).resolve().parent.parent
tpl = (root / 'src/customizer.template.html').read_text(encoding='utf-8')
data = json.loads((root / 'src/patch-data.json').read_text(encoding='utf-8'))
assert '/*DATA*/null' in tpl, 'placeholder missing from template'
out = root / 'dist/T90ABC_Customizer.html'
out.parent.mkdir(exist_ok=True)
out.write_text(tpl.replace('/*DATA*/null', json.dumps(data, separators=(',', ':'))), encoding='utf-8')
print('wrote', out.relative_to(root), out.stat().st_size, 'bytes')
