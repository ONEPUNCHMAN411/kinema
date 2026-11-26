import ast, json, sys
src, out = sys.argv[1], sys.argv[2]
text = open(src, encoding='utf-8').read()
tree = ast.parse(text, mode='exec')
data = None
for node in tree.body:
    if isinstance(node, ast.Assign) and any(getattr(t, 'id', '') == 'SHAKE_LIST' for t in node.targets):
        data = ast.literal_eval(node.value)  # data only: no code is executed
assert data is not None, 'SHAKE_LIST not found'
res = {}
for key, (label, fps, channels) in data.items():
    res[key.lower()] = {
        'label': label,
        'fps': fps,
        'channels': {f'{path}.{idx}': [[f, round(v, 6)] for f, v in pts] for (path, idx), pts in channels.items()},
    }
json.dump({'source': 'Camera Shakify shake data (Ian Hubert, Nathan Vegdahl), CC0 1.0; github.com/EatTheFuture/camera_shakify', 'shakes': res}, open(out, 'w'), separators=(',', ':'))
print(len(res), 'shakes:', ', '.join(sorted(res)))
