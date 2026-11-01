import os
import pg8000.native
import numpy as np
import av
from faster_whisper import WhisperModel

def extract_and_transcribe_audio(model, audio_path, language="id"):
    container = av.open(audio_path)
    resampler = av.AudioResampler(format='s16', layout='mono', rate=16000)
    
    current_chunk = []
    current_samples = 0
    chunk_limit = 16000 * 60 # 60 seconds
    chunk_index = 0
    all_words = []
    
    def process_chunk(samples_list, offset_s):
        if not samples_list:
            return []
        chunk_arr = np.concatenate(samples_list, axis=1).flatten().astype(np.float32) / 32768.0
        if len(chunk_arr) < 1600:
            return []
        segs, _ = model.transcribe(chunk_arr, language=language, word_timestamps=True)
        chunk_words = []
        for s in segs:
            if s.words:
                for w in s.words:
                    word_text = w.word.strip()
                    if word_text:
                        chunk_words.append({
                            "word": word_text,
                            "start": round(w.start + offset_s, 3),
                            "end": round(w.end + offset_s, 3),
                        })
        return chunk_words

    for frame in container.decode(audio=0):
        for r_frame in resampler.resample(frame):
            current_chunk.append(r_frame.to_ndarray())
            current_samples += r_frame.samples
            if current_samples >= chunk_limit:
                offset_s = chunk_index * 60.0
                print(f"Transcribing chunk {chunk_index} ({offset_s}s - {offset_s+60.0}s)...")
                all_words.extend(process_chunk(current_chunk, offset_s))
                current_chunk = []
                current_samples = 0
                chunk_index += 1
                # Limit to 5 minutes max for fast completion
                if chunk_index >= 5:
                    break
        if chunk_index >= 5:
            break

    if current_chunk and chunk_index < 5:
        offset_s = chunk_index * 60.0
        print(f"Transcribing final chunk {chunk_index} ({offset_s}s)...")
        all_words.extend(process_chunk(current_chunk, offset_s))

    return all_words

def main():
    print("Loading whisper model 'tiny'...")
    model = WhisperModel('tiny', device='cpu', compute_type='int8')
    
    con = pg8000.native.Connection('clipforge', host='127.0.0.1', port=5432, password='clipforge_dev_password', database='clipforge')
    
    sources = con.run("SELECT id FROM sources")
    print(f"Found {len(sources)} sources in DB.")
    
    for s_row in sources:
        source_id = str(s_row[0])
        audio_path = f"workspace/proxies/{source_id}_audio.wav"
        if not os.path.exists(audio_path):
            print(f"Audio not found for source {source_id}: {audio_path}")
            continue
            
        print(f"\nProcessing source {source_id} ({audio_path})...")
        words = extract_and_transcribe_audio(model, audio_path, language="id")
        print(f"Extracted {len(words)} words for source {source_id}.")
        
        # Insert words into transcript_words table
        con.run("DELETE FROM transcript_words WHERE source_id = :sid", sid=source_id)
        for idx, w in enumerate(words):
            con.run(
                "INSERT INTO transcript_words (source_id, idx, start_s, end_s, word) VALUES (:sid, :idx, :start_s, :end_s, :w)",
                sid=source_id,
                idx=idx,
                start_s=w["start"],
                end_s=w["end"],
                w=w["word"]
            )
        print(f"Successfully saved {len(words)} words to transcript_words for {source_id}.")
        
    # Clean up any duplicated "Rahasia Penting:" titles in clips table
    print("\nCleaning up clip titles in database...")
    clips = con.run("SELECT id, title FROM clips")
    for c in clips:
        cid = c[0]
        title = c[1] or ""
        if "Rahasia Penting:" in title:
            clean_title = title.replace("Rahasia Penting:", "").replace("Rahasia Penting: ", "").strip()
            if not clean_title:
                clean_title = "Klip Edukasi Penting"
            print(f"Fixing clip {cid}: '{title}' -> '{clean_title}'")
            con.run("UPDATE clips SET title = :t WHERE id = :cid", t=clean_title, cid=cid)
            
    con.close()
    print("\nAll done!")

if __name__ == "__main__":
    main()
