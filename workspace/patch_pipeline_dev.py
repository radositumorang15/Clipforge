with open('crates/pipeline/src/lib.rs', 'r', encoding='utf-8') as f:
    text = f.read()

target1 = '&format!("Faster-Whisper CUDA sedang memproses audio ({:.0}%)...", pct)'
replacement1 = '&{\n                                        let dev_str = data.get("device").and_then(|v| v.as_str()).unwrap_or("cuda").to_uppercase();\n                                        format!("Faster-Whisper {} sedang memproses audio ({:.0}%)...", dev_str, pct)\n                                    }'

target2 = 'info!("Transcription job {} finished successfully", job_id);'
replacement2 = 'let dev_str = data.get("result").and_then(|r| r.get("device")).and_then(|v| v.as_str()).unwrap_or("cuda").to_uppercase();\n                                    info!("Transcription job {} finished successfully on device: {}", job_id, dev_str);'

assert target1 in text, "target1 not found"
assert target2 in text, "target2 not found"

text = text.replace(target1, replacement1, 1).replace(target2, replacement2, 1)

with open('crates/pipeline/src/lib.rs', 'w', encoding='utf-8') as f:
    f.write(text)

print("Updated pipeline with dynamic device logging!")
