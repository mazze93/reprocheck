import json

print(json.dumps({"counts": [5, 8], "attribution": "unresolved"}, sort_keys=True, separators=(",", ":")))
