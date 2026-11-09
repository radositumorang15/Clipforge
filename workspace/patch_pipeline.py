with open('crates/pipeline/src/lib.rs', 'r', encoding='utf-8') as f:
    content = f.read()

target = "if let Ok(chk) = chk_res {"
replacement = """if let Ok(chk) = chk_res {
                            if chk.status() == reqwest::StatusCode::NOT_FOUND {
                                warn!("Whisper job {} not found on sidecar (404), aborting poll", job_id);
                                break;
                            }"""

assert target in content, "Target not found"
content = content.replace(target, replacement, 1)

with open('crates/pipeline/src/lib.rs', 'w', encoding='utf-8') as f:
    f.write(content)
print("Added 404 check to pipeline!")

