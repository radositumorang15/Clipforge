import os

with open('sidecar/main.py', 'r', encoding='utf-8') as f:
    lines = f.readlines()

new_lines = []
skip = False
for line in lines:
    if line.strip().startswith("# Daftarkan direktori runtime library NVIDIA CUDA"):
        skip = True
        new_lines.append("# Daftarkan direktori runtime library NVIDIA CUDA jika tersedia (cublas, cudnn, nvrtc)\n")
        new_lines.append("import sys\n")
        new_lines.append("for _p in sys.path:\n")
        new_lines.append("    if 'site-packages' in _p:\n")
        new_lines.append("        _nvidia_dir = os.path.join(_p, 'nvidia')\n")
        new_lines.append("        if os.path.exists(_nvidia_dir):\n")
        new_lines.append("            for _root, _dirs, _ in os.walk(_nvidia_dir):\n")
        new_lines.append("                if 'bin' in _dirs:\n")
        new_lines.append("                    _bin_path = os.path.join(_root, 'bin')\n")
        new_lines.append("                    try:\n")
        new_lines.append("                        os.add_dll_directory(_bin_path)\n")
        new_lines.append("                        os.environ['PATH'] = _bin_path + ';' + os.environ.get('PATH', '')\n")
        new_lines.append("                    except Exception:\n")
        new_lines.append("                        pass\n")
    elif skip and line.strip().startswith("try:") and "ctranslate2" in lines[lines.index(line)+1]:
        skip = False
        new_lines.append(line)
    elif not skip:
        new_lines.append(line)

with open('sidecar/main.py', 'w', encoding='utf-8', newline='\n') as f:
    f.writelines(new_lines)

print("Updated sidecar/main.py successfully!")

