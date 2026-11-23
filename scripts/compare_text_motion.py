#!/usr/bin/env python3
"""Ukur gerak teks per frame (blur sigma, geseran dx/dy, rasio kontras) dari sebuah video.
Pakai untuk membandingkan video referensi dengan render app.

  python scripts/compare_text_motion.py VIDEO --ref-t 13.9 --t0 13.3 --t1 13.95 --box x0,y0,x1,y1 [--fps 30]
"""
import argparse, subprocess, numpy as np, cv2

def read_frames(path, t0, t1, fps):
    info = subprocess.check_output(
        ["ffprobe","-v","error","-select_streams","v:0","-show_entries","stream=width,height","-of","csv=p=0",path]
    ).decode().strip().split(",")
    W, H = int(info[0]), int(info[1])
    raw = subprocess.check_output(
        ["ffmpeg","-v","error","-ss",str(t0),"-t",str(t1-t0),"-i",path,"-vf",f"fps={fps}","-f","rawvideo","-pix_fmt","gray","-"]
    )
    n = len(raw)//(W*H)
    return np.frombuffer(raw[:n*W*H],np.uint8).reshape(n,H,W), W, H

def ref_frame(path, t):
    fr,W,H = read_frames(path, t, t+0.05, 30)
    return fr[0]

def main():
    ap = argparse.ArgumentParser()
    ap.add_argument("video"); ap.add_argument("--ref-t",type=float,required=True)
    ap.add_argument("--t0",type=float,required=True); ap.add_argument("--t1",type=float,required=True)
    ap.add_argument("--box",required=True); ap.add_argument("--fps",type=int,default=30)
    ap.add_argument("--pad",type=int,default=60)
    a = ap.parse_args()
    x0,y0,x1,y1 = [int(v) for v in a.box.split(",")]
    ref = ref_frame(a.video, a.ref_t)[y0:y1,x0:x1].astype(np.float32)
    c0 = np.percentile(ref,99)-np.median(ref)
    frames,W,H = read_frames(a.video, a.t0, a.t1, a.fps)
    print("t_s   ncc   sigma_px  dx   dy   contrast")
    for i,f in enumerate(frames):
        ya,yb,xa,xb = max(0,y0-a.pad),min(H,y1+a.pad),max(0,x0-a.pad),min(W,x1+a.pad)
        img = f[ya:yb,xa:xb].astype(np.float32)
        best = (-2,None)
        for s in [0,1,2,3,4,5,6,8,10,12,14]:
            r = cv2.GaussianBlur(ref,(0,0),s) if s else ref
            if img.shape[0]<r.shape[0] or img.shape[1]<r.shape[1]: continue
            res = cv2.matchTemplate(img,r,cv2.TM_CCOEFF_NORMED)
            _,mx,_,loc = cv2.minMaxLoc(res)
            if mx>best[0]: best=(mx,(s,loc[0]-(x0-xa),loc[1]-(y0-ya)))
        s,dx,dy = best[1]
        win = f[max(0,y0+dy):y1+dy,max(0,x0+dx):x1+dx].astype(np.float32)
        cr = (np.percentile(win,99)-np.median(win))/c0 if win.size else 0
        print(f"{a.t0+i/a.fps:5.2f}  {best[0]:.2f}  {s:5d}   {dx:4d} {dy:4d}   {cr:.2f}")

if __name__=="__main__":
    main()
