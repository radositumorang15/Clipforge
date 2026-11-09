import urllib.request, json, time

req = urllib.request.Request(
    'http://127.0.0.1:8000/v1/transcribe',
    data=json.dumps({
        'audio_path': 'D:\\flutter_project\\Clipforge\\workspace\\proxies\\508730fa-8c16-4564-bfc2-c15f79c9b71c_audio.wav',
        'language': 'id',
        'model': 'large-v3-turbo',
        'compute_type': 'int8',
        'word_timestamps': True
    }).encode('utf-8'),
    headers={'Content-Type': 'application/json', 'X-Sidecar-Token': 'dev_token_clipforge'}
)
resp = json.loads(urllib.request.urlopen(req).read().decode('utf-8'))
print('Job launched:', resp)
job_id = resp['job_id']

for i in range(20):
    time.sleep(3)
    check_req = urllib.request.Request(f'http://127.0.0.1:8000/v1/jobs/{job_id}', headers={'X-Sidecar-Token': 'dev_token_clipforge'})
    check_resp = json.loads(urllib.request.urlopen(check_req).read().decode('utf-8'))
    print(f"Poll {i}: status={check_resp.get('status')} pct={check_resp.get('pct')} error={check_resp.get('error')}")
    if check_resp.get('status') in ['done', 'failed']:
        if check_resp.get('status') == 'done':
            print('Segments count:', len(check_resp.get('result', {}).get('segments', [])))
        break

