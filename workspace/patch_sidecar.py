with open('sidecar/main.py', 'r', encoding='utf-8') as f:
    text = f.read()

target = "try:\n    import ctranslate2"
replacement = """# Daftarkan direktori runtime library NVIDIA CUDA jika tersedia (cublas, cudnn, nvrtc)
import sys
for _p in sys.path:
    if 'site-packages' in _p:
        _nvidia_dir = os.path.join(_p, 'nvidia')
        if os.path.exists(_nvidia_dir):
            for _root, _dirs, _ in os.walk(_nvidia_dir):
                if 'bin' in _dirs:
                    _bin_path = os.path.join(_root, 'bin')
                    try:
                        os.add_dll_directory(_bin_path)
                        os.environ['PATH'] = _bin_path + ';' + os.environ.get('PATH', '')
                    except Exception:
                        pass

try:
    import ctranslate2"""

assert target in text, "Target string not found!"
new_text = text.replace(target, replacement, 1)

with open('sidecar/main.py', 'w', encoding='utf-8', newline='\n') as f:
    f.write(new_text)

print("Replacement successful!")

