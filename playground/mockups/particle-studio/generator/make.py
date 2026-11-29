import random, math, json, sys
R='/home/claude/pstudio/project/'
def stream(w,h,seed=3,n=900,dust=260):
    random.seed(seed); out=[]
    def bez(p,t):
        a,b,c,d=p; u=1-t
        return (u**3*a[0]+3*u*u*t*b[0]+3*u*t*t*c[0]+t**3*d[0], u**3*a[1]+3*u*u*t*b[1]+3*u*t*t*c[1]+t**3*d[1])
    main=[(-0.05*w,0.38*h),(0.2*w,0.62*h),(0.34*w,0.36*h),(0.5*w,0.47*h)]
    up=[(0.5*w,0.47*h),(0.64*w,0.38*h),(0.8*w,0.22*h),(1.05*w,0.26*h)]
    lo=[(0.5*w,0.47*h),(0.64*w,0.6*h),(0.8*w,0.74*h),(1.05*w,0.68*h)]
    for path,k,wd in((main,int(n*.5),.035),(up,int(n*.25),.022),(lo,int(n*.25),.022)):
        for i in range(k):
            t=random.random(); x,y=bez(path,t)
            s=random.gauss(0,wd*h)
            z=random.random()
            out.append((x+random.gauss(0,4),y+s,0.7+z*1.6,0.25+z*0.65,'#bcd9ff'))
    for i in range(dust):
        z=random.random()
        out.append((random.random()*w,random.random()*h,0.5+z*0.9,0.08+z*0.22,'#e9e6dc'))
    c=''.join('<circle cx="%.1f" cy="%.1f" r="%.2f" opacity="%.2f" fill="%s"></circle>'%p for p in out)
    return '<svg aria-hidden="true" viewBox="0 0 %d %d" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%%; height: 100%%">%s</svg>'%(w,h,c)

CSS='''
body{margin:0}
a{color:#bcd9ff}a:hover{color:#fff}
.t{font-family:Inter,system-ui,sans-serif;color:#ecebe6}
.h{font-family:'Space Grotesk',Inter,sans-serif}
.mut{color:#a3a3ab}
.cue{border-bottom:1px solid #bcd9ff;padding-bottom:1px}
.now{color:#0b0c0f;background:#bcd9ff;border-radius:3px;padding:0 3px}
.said{color:#ecebe6}.unsaid{color:#8f8f98}
.btn{font:500 13px Inter,sans-serif;min-height:44px;padding:0 14px;border-radius:8px;border:1px solid #34353c;background:#15161a;color:#ecebe6;cursor:pointer}
.ico{width:44px;height:44px;display:inline-flex;align-items:center;justify-content:center;border-radius:22px;border:1px solid #34353c;background:#15161a;color:#ecebe6;cursor:pointer;flex:none}
.ico.go{background:#ecebe6;color:#0b0c0f;border-color:#ecebe6}
.me{align-self:flex-end;max-width:86%;background:#23252c;border-radius:12px 12px 2px 12px;padding:10px 12px;font-size:14px;line-height:1.45}
.ai{align-self:flex-start;max-width:92%;font-size:14px;line-height:1.5;color:#d6d5cf}
.box{width:100%;box-sizing:border-box;min-height:44px;border-radius:10px;border:1px solid #34353c;background:#101115;color:#ecebe6;font:400 14px Inter,sans-serif;padding:12px 14px;resize:none}
.code{font:400 12.5px/1.6 ui-monospace,SFMono-Regular,Menlo,monospace;color:#cfd0d6;white-space:pre;margin:0}
.k{color:#bcd9ff}.n{color:#f0c987}
.tick{position:absolute;top:-5px;width:1px;height:14px;background:#bcd9ff}
.lab{position:absolute;top:14px;transform:translateX(-50%);font:400 11px Inter,sans-serif;color:#a3a3ab;white-space:nowrap}
'''
FONT='<link rel="stylesheet" href="https://fonts.googleapis.com/css2?family=Inter:wght@400;500;600&family=Space+Grotesk:wght@500;600&display=swap">'
PLAY='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16"><path d="M4 2.5v11l9-5.5z" fill="currentColor"></path></svg>'
BACK='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M3 8a5 5 0 1 0 1.6-3.7"></path><path d="M3 2.5v3h3"></path></svg>'
SEND='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M8 13V3"></path><path d="M3.5 7.5 8 3l4.5 4.5"></path></svg>'
CODE='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M5.5 4 2 8l3.5 4"></path><path d="M10.5 4 14 8l-3.5 4"></path></svg>'

def text(size):
    return ('<p class="h" style="margin: 0; font-size: %dpx; line-height: 1.35; font-weight: 500">'
    '<span class="said">Out of the dark a stream <span class="cue">gathers</span>. It <span class="cue">turns</span>, and </span>'
    '<span class="now">splits</span>'
    '<span class="unsaid"> in two. The two arms <span class="cue">quicken</span>, <span class="cue">meet</span> again, and <span class="cue">settle</span>.</span></p>')%size

def transport():
    cues=[('gathers',12),('turns',28),('splits',41),('quicken',62),('meet',76),('settle',90)]
    ticks=''.join('<span class="tick" style="left: %d%%"></span><span class="lab" style="left: %d%%">%s</span>'%(p,p,n) for n,p in cues)
    return ('<div style="display: flex; align-items: center; gap: 14px">'
    '<button class="ico go" aria-label="Play">'+PLAY+'</button>'
    '<button class="ico" aria-label="Play again from the start">'+BACK+'</button>'
    '<div style="position: relative; flex: 1; height: 4px; border-radius: 2px; background: #2a2b31; margin-bottom: 14px">'
    '<div style="width: 41%; height: 100%; border-radius: 2px; background: #ecebe6"></div>'+ticks+'</div>'
    '<label class="t mut" style="font-size: 12px; display: flex; align-items: center; gap: 8px">Pace<select class="btn" style="min-height: 44px"><option>Reading</option><option>Slow</option><option>Fast</option></select></label>'
    '</div>')

def chat(extra=''):
    return ('<div style="display: flex; flex-direction: column; gap: 12px; flex: 1; min-height: 0; overflow: hidden">'
    '<div class="t me">A stream gathers out of the dark, turns, and splits in two. Then the arms speed up, meet again and settle.</div>'
    '<div class="t ai">A stream of 8,000 gathers on “gathers”, bends on “turns”, and forks on “splits”. The two arms run faster from “quicken” and come back together on “meet”.</div>'
    '<div class="t me">Slower at the start. And the arms should be thinner than the stream.</div>'
    '<div class="t ai">Slowed the gathering to six seconds. Each arm is now about half the width of the stream.</div>'
    +extra+'</div>')

def composer():
    return ('<div style="display: flex; gap: 8px; align-items: flex-end">'
    '<div style="flex: 1"><label class="t mut" for="say" style="font-size: 12px; display: block; margin-bottom: 6px">Say what should happen</label>'
    '<textarea id="say" class="box" rows="2">Make the split wider, like a delta</textarea></div>'
    '<button class="ico go" aria-label="Send">'+SEND+'</button></div>')

def page(title,body,w,h):
    return ('<!doctype html>\n<html lang="en">\n<head>\n<meta charset="utf-8">\n<title>'+title+'</title>\n<script src="./support.js"></script>\n</head>\n<body>\n<x-dc>\n<helmet>\n'+FONT+'\n<style>'+CSS+'</style>\n</helmet>\n'+body+'\n</x-dc>\n'
    '<script type="text/x-dc" data-dc-script data-props=\'{"$preview":{"width":WW,"height":HH}}\'>\nclass Component extends DCLogic {\nrenderVals() {\nreturn {};\n}\n}\n</script>\n</body>\n</html>\n').replace('WW',str(w)).replace('HH',str(h))

W,H=1280,800
# A: particles fill the screen
A=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'
 +stream(W,H)+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: flex-end; gap: 28px; padding: 40px; min-width: 0">'
 '<div style="max-width: 640px">'+text(30)+'</div>'+transport()+'</div>'
 '<div style="position: relative; width: 360px; flex: none; display: flex; flex-direction: column; gap: 16px; padding: 24px; background: rgba(11,12,15,.78); border-left: 1px solid #22232a; box-sizing: border-box">'
 +chat()+composer()+'</div></div>')
open(R+'Main.dc.html','w').write(page('Particles fill the screen',A,W,H))

# B: side by side
def left(extra=''):
    return ('<div style="width: 420px; flex: none; display: flex; flex-direction: column; gap: 20px; padding: 28px; border-right: 1px solid #22232a; box-sizing: border-box; background: #0f1014">'
    '<div><div class="mut" style="font-size: 12px; margin-bottom: 10px">The text</div>'+text(21)+'</div>'
    '<hr style="border: 0; border-top: 1px solid #22232a; width: 100%; margin: 0">'
    +chat(extra)+composer()+'</div>')
B=('<div class="t" style="width: 100%; min-height: 800px; background: #0b0c0f; display: flex">'+left()+
 '<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">'
 '<div style="position: relative; flex: 1; min-height: 600px; overflow: hidden">'+stream(860,640,seed=5)+'</div>'
 '<div style="padding: 20px 28px 30px; border-top: 1px solid #22232a">'+transport()+'</div></div></div>')
open(R+'Side.dc.html','w').write(page('Text and talk beside the particles',B,W,H))

# C: what the AI wrote
code=('<span class="k">things</span>\n'
'  <span class="k">stream</span>   8000   path, runs <span class="n">0.25</span>, water\n'
'  <span class="k">upper</span>    2000   path, runs <span class="n">0.25</span>, water\n'
'  <span class="k">lower</span>    2000   path, runs <span class="n">0.25</span>, water\n\n'
'<span class="k">beats</span>\n'
'  gathers   add stream, over <span class="n">6</span>\n'
'  turns     ease stream path, over <span class="n">3</span>\n'
'  splits    add upper, lower\n'
'            move stream to upper, lower\n'
'            as they pass the fork\n'
'  quicken   ease runs to <span class="n">0.6</span>, over <span class="n">2</span>\n'
'  meet      ease paths together, over <span class="n">3</span>\n'
'  settle    ease runs to <span class="n">0.04</span>, over <span class="n">4</span>\n'
'  end       remove all, over <span class="n">5</span>')
drawer=('<div style="width: 340px; flex: none; display: flex; flex-direction: column; gap: 18px; padding: 24px; border-left: 1px solid #22232a; background: #0f1014; box-sizing: border-box">'
 '<div style="display: flex; align-items: center; justify-content: space-between"><div class="h" style="font-size: 15px; font-weight: 600">What the AI wrote</div><button class="btn">Hide</button></div>'
 '<pre class="code">'+code+'</pre>'
 '<hr style="border: 0; border-top: 1px solid #22232a; width: 100%; margin: 0">'
 '<div><div class="mut" style="font-size: 12px; margin-bottom: 8px">Particles</div>'
 '<table style="width: 100%; border-collapse: collapse; font-size: 13px"><thead><tr><th style="text-align: left; font-weight: 500; padding: 4px 0" class="mut">Thing</th><th style="text-align: right; font-weight: 500" class="mut">Asked</th><th style="text-align: right; font-weight: 500" class="mut">Given</th></tr></thead>'
 '<tbody><tr><td style="padding: 4px 0">stream</td><td style="text-align: right">8,000</td><td style="text-align: right">8,000</td></tr><tr><td style="padding: 4px 0">upper</td><td style="text-align: right">2,000</td><td style="text-align: right">2,000</td></tr><tr><td style="padding: 4px 0">lower</td><td style="text-align: right">2,000</td><td style="text-align: right">2,000</td></tr><tr><td style="padding: 4px 0" class="mut">at rest</td><td></td><td style="text-align: right" class="mut">8,000</td></tr></tbody></table></div>'
 '</div>')
C=('<div class="t" style="width: 100%; min-height: 800px; background: #0b0c0f; display: flex">'+left()+
 '<div style="flex: 1; min-width: 0; display: flex; flex-direction: column">'
 '<div style="position: relative; flex: 1; min-height: 600px; overflow: hidden">'+stream(520,640,seed=5,n=700,dust=160)+
 '</div><div style="padding: 20px 28px 30px; border-top: 1px solid #22232a">'+transport()+'</div></div>'+drawer+'</div>')
open(R+'Wrote.dc.html','w').write(page('With what the AI wrote',C,W,H))

idx={"v":3,"createdOnFiles":{"v":1,"at":"2026-11-20T19:20:00Z"},"title":"Particle studio — first sketches","launch":{"view":"canvas"},"pages":[],
"boards":{"Main.dc.html":{"x":0,"y":0,"w":W,"h":H,"title":"A. Particles fill the screen","expand":"fill"},
"Side.dc.html":{"x":1360,"y":0,"w":W,"h":H,"title":"B. Text and talk beside the particles","expand":"fill"},
"Wrote.dc.html":{"x":2720,"y":0,"w":W,"h":H,"title":"C. B, with what the AI wrote showing","expand":"fill"}},
"order":["Main.dc.html","Side.dc.html","Wrote.dc.html"],"notes":{},"designSystems":[]}
json.dump(idx,open(R+'canvas.json','w'),indent=1)
