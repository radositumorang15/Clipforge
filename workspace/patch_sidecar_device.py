with open('sidecar/main.py', 'r', encoding='utf-8') as f:
    text = f.read()

target1 = """            # Gunakan CUDA jika tersedia, fallback ke CPU (PRD Bagian 18.1)
            device = "cuda" if (CUDA_AVAILABLE or (TORCH_AVAILABLE and torch and torch.cuda.is_available())) else "cpu"
            model_key = f"whisper_{model_id}_{device}\""""

replacement1 = """            # Gunakan CUDA jika tersedia, fallback ke CPU (PRD Bagian 18.1)
            device = "cuda" if (CUDA_AVAILABLE or (TORCH_AVAILABLE and torch and torch.cuda.is_available())) else "cpu"
            jobs_db[jid]["device"] = device
            model_key = f"whisper_{model_id}_{device}\""""

target2 = """            jobs_db[jid]["result"] = {
                "language": info_lang,"""

replacement2 = """            jobs_db[jid]["result"] = {
                "device": device,
                "language": info_lang,"""

assert target1 in text, 'target1 not found'
assert target2 in text, 'target2 not found'

text = text.replace(target1, replacement1, 1).replace(target2, replacement2, 1)

with open('sidecar/main.py', 'w', encoding='utf-8', newline='\n') as f:
    f.write(text)
print('Updated sidecar/main.py with explicit device reporting!')

