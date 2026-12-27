import json, os, socket
def ask(method, **params):
    s = socket.socket(socket.AF_UNIX)
    s.settimeout(20)
    s.connect(os.path.expanduser("~/.local/state/synagy-code/default.sock"))
    s.sendall((json.dumps({"method": method, "params": params}) + "\n").encode())
    print(method, s.makefile().readline().strip()[:400])
print(ask("hello"))
here = os.getcwd()
for run in ["ls -la", "top -l 1 | head -20", "git log --oneline | head; echo $PATH"]:
    ask("create", cwd=here, run=run, env=dict(os.environ))
