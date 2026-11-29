import random, math, json
exec(open('/home/claude/pstudio/gen/make2.py').read())
CSS3=CSS2+'''
.seg{display:inline-flex;padding:3px;border-radius:10px;background:rgba(15,16,20,.9);border:1px solid #22232a}
.seg button{min-height:38px;padding:0 16px;border:0;border-radius:7px;background:none;color:#b4b4bc;font:500 13px Inter,sans-serif;cursor:pointer}
.seg button.on{background:#ecebe6;color:#0b0c0f}
.pan{width:216px;padding:8px;border-radius:12px;background:rgba(15,16,20,.9);border:1px solid #22232a;display:flex;flex-direction:column;gap:2px}
.pan h3{margin:0;padding:6px 12px;font:500 12px Inter,sans-serif;color:#a3a3ab}
.ly.sub{padding-left:34px;min-height:40px}
.ent{display:flex;flex-wrap:wrap;gap:6px;padding:4px 8px 8px}
.ent button{min-height:40px;padding:0 12px;border-radius:20px;border:1px solid #34353c;background:#15161a;color:#ecebe6;font:400 13px Inter,sans-serif;cursor:grab}
.cast{display:flex;gap:4px;flex-wrap:wrap;margin-top:auto}
.cast em{font-style:normal;font-size:10.5px;padding:1px 7px;border-radius:9px;background:#2b2d35;color:#d6d5cf}
.cast em.w{background:#ecebe6;color:#0b0c0f}
'''
def blob(cx,cy,rx,ry,n,col,lo=0.8,hi=1.7,a0=0.35,a1=0.5):
    return [(cx+random.gauss(0,rx),cy+random.gauss(0,ry),lo+random.random()*(hi-lo),a0+random.random()*a1,col) for i in range(n)]
def ptree(x,y,s,col='#9fd6a5'):
    o=[]
    for i in range(int(26*s)):
        t=random.random(); o.append((x+random.gauss(0,1.6),y-t*46*s,1.1,0.75,'#b89b76'))
    o+=blob(x+2,y-66*s,17*s,15*s,int(120*s),col)
    return o
def landscape(seed=21):
    random.seed(seed); o=[]
    ridge=[(300,250),(390,160),(450,205),(520,120),(610,215),(690,170),(790,255)]
    for i in range(520):
        k=random.randrange(len(ridge)-1); t=random.random()
        x=ridge[k][0]+(ridge[k+1][0]-ridge[k][0])*t; y=ridge[k][1]+(ridge[k+1][1]-ridge[k][1])*t
        d=random.random()**2*70
        o.append((x+random.gauss(0,3),y+d,0.6,0.16+0.2*(1-d/70),'#9aa3b5'))
    for bx,by in((640,128),(690,104),(722,146)):
        o+=blob(bx,by,7,2.5,22,'#f4f1e8',0.6,1.0,0.5,0.4)
    for tx,ty,ts in((340,470,1.0),(410,452,0.8),(520,482,1.15),(790,402,0.75),(850,424,0.9)):
        o+=ptree(tx,ty,ts)
    for i in range(1500):
        t=random.random(); x=280+t*640
        y=560+math.sin(t*4.2)*46+t*-10+random.gauss(0,16)
        z=random.random(); o.append((x,y,0.7+z*1.5,0.25+z*0.6,'#bcd9ff'))
    for i in range(240):
        t=random.random(); x=280+t*640; y=604+math.sin(t*4.2)*46+t*-10+random.gauss(0,3)
        o.append((x,y,0.9,0.5,'#d8b98a'))
    for i in range(160):
        x=560+random.random()*110; o.append((x,512-random.random()*18,0.8,0.55,'#c7e08a'))
    # boat on the river
    bx=600; by=560+math.sin((bx-280)/640*4.2)*46-5
    for i in range(110):
        t=random.random()*2-1; o.append((bx+t*26,by-6+abs(t)**2*-7+random.gauss(0,1.6)+6,1.1,0.9,'#f0c987'))
    for i in range(40):
        o.append((bx+random.gauss(0,1.2),by-10-random.random()*30,1.0,0.85,'#f0c987'))
    # rabbit
    o+=blob(716,470,9,7,90,'#ffffff',0.8,1.4,0.6,0.35)+blob(727,458,5,4.5,40,'#ffffff',0.8,1.3,0.6,0.35)
    for i in range(26):
        o.append((729+random.gauss(0,1.2),452-random.random()*16,0.9,0.85,'#ffffff'))
        o.append((734+random.gauss(0,1.2),453-random.random()*14,0.9,0.85,'#ffffff'))
    return o
MOLS=[('Water','#6fb7ff'),('Green','#7fd68a'),('Ember','#ff8a4c'),('Earth','#c9a36b'),('Air','#dfe8f2'),('Gold','#f3d36b'),('Violet','#b89cff')]
MADE=[('Leaf','#7accb1'),('Wood','#db9b61'),('Mist','#a7d0f9'),('Flame','#f0c28e'),('Everything','#f4ebd7')]
CHEV_R='<svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M6 3l5 5-5 5"></path></svg>'
CHEV_L='<svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3 5 8l5 5"></path></svg>'
def molrow():
    show=MADE[:2]+MOLS[:2]; more=len(MADE+MOLS)-len(show)
    sw=''.join('<span style="width: 18px; height: 18px; border-radius: 9px; background: %s; border: 2px solid #16171b; margin-left: %s"></span>'%(c,'0' if k==0 else '-7px') for k,(n,c) in enumerate(show))
    return ('<button class="ly" style="margin-top: 4px; border-top: 1px solid #22232a; padding-top: 6px; min-height: 64px; gap: 8px; align-items: center" aria-label="Molecules, twelve. Open the molecules editor">'
            '<span style="display: flex; flex-direction: column; gap: 8px; align-items: flex-start"><span style="font: 500 12px Inter,sans-serif; color: #a3a3ab">Molecules</span>'
            '<span style="display: inline-flex; align-items: center">'+sw+'<span style="margin-left: 8px; font: 500 12px Inter,sans-serif; color: #a3a3ab">+%d</span></span></span>'
            '<span style="margin-left: auto; color: #ecebe6; display: inline-flex">'%more+CHEV_R+'</span></button>')
def panel(sel):
    L=[('mountains','#9aa3b5','Mountains','',0),('wind','#d9c7ff','Wind','',0),('birds','#f4f1e8','Bird','3',0),('trees','#9fd6a5','Tree','5',0),('river','#bcd9ff','River','',0),('boat','#f0c987','Boat','',1),('bank','#d8b98a','Riverbank','',0),('grass','#c7e08a','Grass','',0),('rabbit','#ffffff','Rabbit','',0)]
    ly=''.join('<button class="ly%s%s" style="min-height: 40px"><span class="sw" style="background: %s"></span>%s<small>%s</small></button>'%(' sub' if sub else '',' on' if k==sel else '',c,n,cnt) for k,c,n,cnt,sub in L)
    return '<div class="pan"><h3>Entities</h3>'+ly+molrow()+'</div>'
def crumb(parts):
    out='<nav aria-label="Where you are" style="display: flex; align-items: center; gap: 7px; padding: 0 12px; min-height: 40px; font: 500 13px Inter,sans-serif">'
    for i,p in enumerate(parts):
        if i: out+='<span class="mut" aria-hidden="true">/</span>'
        out+=('<span style="color: #ecebe6">%s</span>'%p) if i==len(parts)-1 else ('<a href="#" style="color: #a3a3ab; text-decoration: none; padding: 11px 0">%s</a>'%p)
    return out+'</nav>'
def seg(on):
    return '<div class="seg" role="group" aria-label="View"><button class="%s">Sketch</button><button class="%s">Particles</button></div>'%('on' if on=='s' else '','on' if on=='p' else '')
S3=[('Meadow','Grass and trees in a light wind.',['rabbit']),('Valley','A river with a boat going upstream.',['rabbit','boat']),('Ocean','Swell. The boat catches a wave.',['rabbit','boat']),('Sky','The rabbit becomes a bird.',['bird'])]
def strip3(on):
    out='<div style="display: flex; align-items: stretch; overflow-x: auto; padding-bottom: 2px">'
    for i,(name,d,cast) in enumerate(S3):
        if i: out+='<span style="flex: none; width: 10px"></span>'
        out+='<button class="sc%s"><b>%s</b><span>%s</span></button>'%(' on' if name==on else '',name,d)
    return out+'<span style="flex: none; width: 10px"></span><button class="add" aria-label="Add a scene">'+PLUS+'</button></div>'
def scope(text):
    return '<div class="mut" style="font-size: 12px; line-height: 1.45">'+text+'</div>'
def talk3(title,sc,msgs,box,pen=False):
    m=''.join('<div class="t %s">%s</div>'%(k,v) for k,v in msgs)
    return ('<div style="position: relative; width: 360px; flex: none; display: flex; flex-direction: column; gap: 14px; padding: 24px; background: rgba(11,12,15,.84); border-left: 1px solid #22232a; box-sizing: border-box">'
    +(('<div class="h" style="font-size: 15px; font-weight: 600">'+title+'</div>') if title else '')+sc+
    '<div style="display: flex; flex-direction: column; gap: 12px; flex: 1; min-height: 0; overflow: hidden">'+m+'</div>'
    '<div><label class="t mut" for="say" style="font-size: 12px; display: block; margin-bottom: 6px">Say what should happen</label><textarea id="say" class="box" rows="2">'+box+'</textarea></div>'
    '<div style="display: flex; gap: 8px; align-items: center"><button class="ico" aria-label="Attach a sketch">'+CLIP+'</button><span style="flex: 1"></span><button class="ico go" aria-label="Send">'+SEND+'</button></div></div>')
WCSS='''
.wd{max-width:640px;padding:16px 20px;border-radius:12px;background:rgba(15,16,20,.86);border:1px solid #22232a;position:relative}
.wd p{margin:0;font:500 21px/1.55 'Space Grotesk',Inter,sans-serif;color:#b9b9c1}
.mk{color:#ecebe6;border-bottom:2px solid #ecebe6;padding-bottom:1px;cursor:pointer}
.mk.on{background:#ecebe6;color:#0b0c0f;border-radius:4px;padding:0 5px;border-bottom:0}
.pick{background:#3d5a80;color:#fff;border-radius:3px;padding:0 3px}
.pop{position:absolute;bottom:calc(100% - 96px);left:300px;display:flex;gap:6px;padding:6px;border-radius:10px;background:#1c1c20;border:1px solid #2e2e34;box-shadow:0 14px 34px rgba(0,0,0,.6)}
'''
PAUSE='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16"><path d="M4 2.5h3v11H4zM9 2.5h3v11H9z" fill="currentColor"></path></svg>'
WAVE='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M2 8v0M5 5v6M8 3v10M11 5.5v5M14 7.5v1"></path></svg>'
MIC='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><rect x="6" y="2" width="4" height="7.5" rx="2"></rect><path d="M3.5 7.5a4.5 4.5 0 0 0 9 0M8 12v2"></path></svg>'
RCSS='''
.rec{display:flex;align-items:center;gap:14px;min-height:44px}
.rb{width:40px;height:40px;border-radius:20px;border:0;display:inline-flex;align-items:center;justify-content:center;cursor:pointer;flex:none;background:#ecebe6;color:#0b0c0f}
.rb.q{background:none;color:#b4b4bc}
.rb.q:hover{background:#23252c;color:#ecebe6}
.rb.stop{background:none;box-shadow:inset 0 0 0 1.5px #ff6b5e;color:#ff6b5e}
.rt{font:400 12px Inter,sans-serif;font-variant-numeric:tabular-nums;color:#a3a3ab;white-space:nowrap}
.rl{font:500 14px Inter,sans-serif;color:#ecebe6}
.tx{display:inline-flex;align-items:center;gap:8px;min-height:44px;padding:0 4px;border:0;background:none;color:#a3a3ab;font:400 13px Inter,sans-serif;cursor:pointer}
.tx:hover{color:#ecebe6}
.dot{width:8px;height:8px;border-radius:4px;background:#ff6b5e;flex:none}
.mn{position:absolute;right:0;bottom:48px;min-width:196px;padding:6px;border-radius:12px;background:#1a1b20;border:1px solid #2c2d34;box-shadow:0 16px 36px rgba(0,0,0,.55);display:flex;flex-direction:column}
.mn button{display:flex;align-items:center;gap:10px;min-height:40px;padding:0 10px;border:0;border-radius:8px;background:none;color:#ecebe6;font:400 13px Inter,sans-serif;text-align:left;cursor:pointer}
.mn button:hover{background:#26272e}
.mn hr{border:0;border-top:1px solid #2c2d34;margin:4px 6px}
'''
STOP='<svg aria-hidden="true" width="14" height="14" viewBox="0 0 14 14"><rect x="2" y="2" width="10" height="10" rx="2" fill="currentColor"></rect></svg>'
DOTS='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="currentColor"><circle cx="3" cy="8" r="1.4"></circle><circle cx="8" cy="8" r="1.4"></circle><circle cx="13" cy="8" r="1.4"></circle></svg>'
TRASH='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M3 4.5h10M6.5 4.5V3h3v1.5M4.5 4.5l.6 8.5h5.8l.6-8.5"></path></svg>'
def wavebars(done,n=110,live=False,label='The recording'):
    random.seed(4); out=''
    for k in range(n):
        h=3+abs(math.sin(k*0.37)*math.sin(k*0.11+1))*18+random.random()*4
        if live:
            if k/n>done: h=2
            col='#ff6b5e' if k/n<=done and k/n>done-0.06 else ('#8a8b93' if k/n<=done else '#2e2f36')
        else:
            col='#ecebe6' if k/n<done else '#3a3b43'
        out+='<rect x="%d" y="%.1f" width="2" height="%.1f" rx="1" fill="%s"></rect>'%(k*5,14-h/2,h,col)
    return '<svg role="img" aria-label="%s" viewBox="0 0 %d 28" preserveAspectRatio="none" style="flex: 1; height: 28px; min-width: 0">%s</svg>'%(label,n*5,out)
def rec_empty():
    return '<div class="rec"><button class="rb" aria-label="Record">'+MIC+'</button><span style="flex: 1"></span><button class="tx">'+CLIP+'Attach a file</button></div>'
def rec_recording():
    return '<div class="rec"><button class="rb stop" aria-label="Stop recording">'+STOP+'</button><span class="dot"></span>'+wavebars(0.42,live=True,label='Sound coming in')+'<span class="rt" style="color: #ecebe6">0:09</span></div>'
def rec_timing():
    return ('<div class="rec"><span class="rb q" aria-hidden="true">'+WAVE+'</span><div style="flex: 1"><div class="rl" style="font-weight: 400; color: #d6d5cf">Timing the words to your voice</div>'
            '<div style="height: 2px; border-radius: 1px; background: #2e2f36; margin-top: 8px"><div style="width: 38%; height: 100%; border-radius: 1px; background: #ecebe6"></div></div></div><span class="rt">0:24</span></div>')
def rec_ready(playing=False,done=0.18,menu=False):
    m=('<div class="mn"><button>'+MIC+'Record again</button><button>'+CLIP+'Attach a different file</button><hr><button>'+TRASH+'Clear the recording</button></div>') if menu else ''
    return ('<div class="rec"><button class="rb" aria-label="'+('Pause' if playing else 'Play')+'">'+(PAUSE if playing else PLAY)+'</button>'+wavebars(done)+
            '<span class="rt">'+('0:07' if playing else '0:04')+' / 0:24</span><div style="position: relative"><button class="rb q" aria-label="More">'+DOTS+'</button>'+m+'</div></div>')
PG0=None
PG=[('1','The valley','The valley is quiet. A river runs through it…'),('2','Only the river','Later, only the river is left. It lifts…'),('3','Over the mountains','The bird goes up over the mountains…')]
def pager(n,of):
    out='<div style="display: flex; align-items: stretch; gap: 10px; margin-top: 12px; overflow-x: auto; max-width: 640px">'
    for num,title,first in PG[:of]:
        out+='<button class="sc%s" style="width: 168px; min-height: 64px; padding: 8px 12px; gap: 4px"><b>%s</b><span style="white-space: nowrap; overflow: hidden; text-overflow: ellipsis; display: block; width: 100%%">%s</span></button>'%(' on' if int(num)==n else '',title,first)
    return out+'<button class="add" style="min-height: 64px; width: 56px" aria-label="New page">'+PLUS+'</button></div>'
def words(on,pick=False,playing=False,audio=True,extra=None,pg=(1,3),body=None):
    marks=['quiet','river','ocean','bird']+([extra] if extra else [])
    def w(x):
        if x in marks: return '<span class="mk%s">%s</span>'%(' on' if x==on else '',x)
        return x
    said='<span style="color: #ecebe6">'; now='<span style="border-bottom: 2px dotted #bcd9ff; color: #ecebe6">'
    if body is not None:
        pass
    elif playing:
        body=(said+'The valley is '+w('quiet')+'. A '+w('river')+' runs through it, and a boat is </span>'+now+'going</span> upstream. Past the last bend it opens into the '+w('ocean')+', where the boat catches a '+w('wave')+'. Then the rabbit looks up, and is a '+w('bird')+'.')
    else:
        body=('The valley is '+w('quiet')+'. A '+w('river')+' runs through it, and a boat is going upstream. Past the last bend it opens into the '+w('ocean')+', where the boat catches a '+w('wave')+'. Then the rabbit looks up, and is a '+w('bird')+'.')
    bar='<div style="margin-top: 14px; padding-top: 10px; border-top: 1px solid #22232a">'+(rec_ready(playing,0.3 if playing else 0.18) if audio else rec_empty())+'</div>'
    return '<div><div class="wd"><p>'+body+'</p>'+bar+'</div>'+pager(*pg)+'</div>'
def penbtn(on=False,paint=None):
    dot=('<span style="position: absolute; right: 4px; bottom: 4px; width: 12px; height: 12px; border-radius: 6px; background: %s; box-shadow: 0 0 0 2px #0b0c0f"></span>'%paint) if paint else ''
    return '<button class="ico'+(' go' if on else '')+'" style="position: relative; box-shadow: 0 6px 18px rgba(0,0,0,.45)" aria-label="Pen: draw on the scene"'+(' aria-pressed="true"' if on else '')+'>'+PEN+dot+'</button>'
def left(panelhtml,pen=False):
    return '<div style="display: flex; align-items: flex-start; gap: 10px">'+panelhtml+penbtn(pen)+'</div>'
def shell(bg,sel,segon,chat,bottom=None,pen=False):
    return ('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+bg+
     '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
     '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'+left(panel(sel),pen)+seg(segon)+'<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
     +(bottom or words('river',playing=(segon=='p')))+'</div>'+chat+'</div>')

Hh=shell(dots(landscape()+dust(W,H,160,8),W,H),'boat','p',
 talk3('Boat',scope('This boat, as it is in this scene. Double-click it to open the Boat itself.'),[('me','The boat paddles upstream.'),('ai','The boat rides on the river and moves against the flow. If you reshape the river, it stays on it.'),('me','At “ocean” it’s on the ocean, catching a wave.'),('ai','Same boat. There it rides the surface and travels with a crest. From “river” to “ocean” it crosses over as itself.')],'Slower, like it’s hard work'))
open(R+'Studio.dc.html','w').write(page('The studio, particles view',Hh,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# Sketch view with a tree being reshaped
def hd(x,y): return '<rect x="%d" y="%d" width="9" height="9" fill="#0b0c0f" stroke="#ffffff" stroke-width="1.5"></rect>'%(x-4,y-4)
sk=('<svg role="img" aria-label="The same scene as doodles. One tree is selected and its trunk is being bent with handles." viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" fill="none" stroke-linecap="round" stroke-linejoin="round">'
 '<path stroke="#9aa3b5" stroke-width="2.5" d="M300 250 L390 160 L450 205 L520 120 L610 215 L690 170 L790 255"></path>'
 '<g stroke="#d9c7ff" stroke-width="2.5"><path d="M300 320 c 34 -16, 52 16, 86 0 s 52 -16, 86 0"></path><path d="M460 308 472 320 458 330"></path></g>'
 '<g stroke="#f4f1e8" stroke-width="2.5"><path d="M628 128 l12 10 l12 -10"></path><path d="M680 104 l10 8 l10 -8"></path><path d="M712 146 l10 8 l10 -8"></path></g>'
 +tree(340,470,1.0,'#9fd6a5')+tree(410,452,0.8,'#9fd6a5')+tree(790,402,0.75,'#9fd6a5')+tree(850,424,0.9,'#9fd6a5')+
 '<g stroke="#ffffff" stroke-width="3.2"><path d="M520 482 C 524 458, 540 440, 566 428"></path><path d="M566 428 c -26 -10, -22 -46, 8 -50 c 22 -22, 50 4, 40 28 c 10 20, -20 34, -48 22"></path></g>'
 '<g stroke="#8f8f98" stroke-width="1"><path d="M520 482 L512 452"></path><path d="M566 428 L548 418"></path></g>'
 +hd(520,482)+hd(566,428)+'<circle cx="512" cy="452" r="4" fill="#ffffff"></circle><circle cx="548" cy="418" r="4" fill="#ffffff"></circle>'
 '<path stroke="#555761" stroke-width="2" stroke-dasharray="4 5" d="M520 482 L522 428"></path>'
 '<g stroke="#bcd9ff" stroke-width="3"><path d="M290 560 C 400 600, 480 610, 560 580 S 760 500, 900 540"></path><path d="M872 520 900 540 870 552"></path></g>'
 '<path stroke="#d8b98a" stroke-width="2.5" d="M285 604 C 400 644, 480 654, 562 624 S 760 546, 905 584"></path>'
 '<g stroke="#f0c987" stroke-width="2.5"><path d="M574 566 q 26 16 52 0"></path><path d="M600 566 L600 532 L620 556"></path></g>'
 '<g stroke="#c7e08a" stroke-width="2.2"><path d="M560 512 l3 -16 M572 514 l-2 -18 M584 512 l4 -15 M598 515 l0 -17 M612 512 l-3 -15 M626 514 l4 -16 M640 512 l-1 -17 M654 514 l3 -15"></path></g>'
 '<g stroke="#ffffff" stroke-width="2.5"><ellipse cx="716" cy="470" rx="13" ry="9"></ellipse><circle cx="729" cy="458" r="6"></circle><path d="M729 452 l-1 -15 M734 453 l3 -14"></path></g>'
 '</svg>')
chips2=''.join('<span class="chip" style="left: %d%%; top: %d%%; background: %s">%s</span>'%(x,y,c,t) for x,y,c,t in [(46,39,'#ffffff','tree 3'),(47,76,'#f0c987','boat · rides on river'),(58,58,'#ffffff','rabbit · cast')])
Ii=shell(dots(dust(W,H,200,8),W,H)+sk+chips2,'trees','s',
 talk3('Tree 3',scope('This tree, as it is in this scene. Double-click it to open the Tree itself.'),[('me','This one leans out over the water.'),('ai','Bent tree 3’s trunk to your new line. Its points move with the trunk, so nothing was remade. The other four are unchanged.'),('me','And it blows a little more than the others.'),('ai','Tree 3 now catches the wind more. That is set on this tree, in this scene only.')],'At “ocean” it has fallen'),pen=True)
open(R+'StudioSketch.dc.html','w').write(page('The studio, sketch view',Ii,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# J: inside an entity
CRUMB='<svg aria-hidden="true" width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round" stroke-linejoin="round"><path d="M10 3 5 8l5 5"></path></svg>'
big=('<svg role="img" aria-label="The Tree entity alone, drawn large: a trunk with two branches and a canopy, with handles on the trunk" viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" fill="none" stroke-linecap="round" stroke-linejoin="round">'
 '<g stroke="#9fd6a5" stroke-width="4"><path d="M470 640 C 474 560, 468 480, 476 400"></path><path d="M474 500 C 440 470, 420 450, 400 410"></path><path d="M472 460 C 510 430, 530 410, 548 372"></path>'
 '<path d="M476 400 c -70 -8, -110 -70, -70 -120 c 6 -70, 96 -92, 136 -44 c 66 -14, 104 56, 64 104 c 10 50, -60 78, -130 60"></path></g>'
 +hd(470,640)+hd(474,500)+hd(476,400)+hd(400,410)+hd(548,372)+
 '<path stroke="#555761" stroke-width="1.5" stroke-dasharray="3 6" d="M300 640 L650 640"></path>'
 '</svg>')
chipsJ=''.join('<span class="chip" style="left: %d%%; top: %d%%; background: %s">%s</span>'%(x,y,c,t) for x,y,c,t in [(39,81,'#d8b98a','held firm here'),(45,49,'#9fd6a5','bends from the foot')])
J=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(dust(W,H,120,8),W,H)+big+chipsJ+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'
 +left('<div class="pan">'+crumb(['“river”','Tree'])+'</div>',True)
 +seg('s')+'<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
 '<span></span></div>'
 +talk3('Tree',scope('The Tree itself, wherever it is used.'),[('me','A tree. It sways in the wind, more at the top than the bottom.'),('ai','The trunk and branches you drew are its bones. It is held firm at the foot and bends more toward the top, following whatever wind is in the scene.'),('me','Make it look like an oak.'),('ai','Made a realistic oak from your doodle and placed its points on your bones. All eight trees now use it.')],'The leaves shimmer a little',pen=True)
 +'</div>')
open(R+'Entity.dc.html','w').write(page('Inside an entity',J,W,H).replace('<style>','<style>'+CSS3,1))

# K: inside an entity that has parts
rv=('<svg role="img" aria-label="The River entity alone: a long curving line with an arrowhead, and a small boat drawn on it" viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" fill="none" stroke-linecap="round" stroke-linejoin="round">'
 '<g stroke="#bcd9ff" stroke-width="4"><path d="M300 470 C 420 520, 500 560, 600 500 S 760 360, 880 420"></path><path d="M846 392 880 420 842 432"></path></g>'
 +hd(300,470)+hd(600,500)+hd(880,420)+
 '<g stroke="#f0c987" stroke-width="3.5"><path d="M520 520 q 34 22 68 0"></path><path d="M554 522 L554 470 L582 508"></path></g>'
 '</svg>')
chipsK=''.join('<span class="chip" style="left: %d%%; top: %d%%; background: %s">%s</span>'%(x,y,c,t) for x,y,c,t in [(40,70,'#f0c987','boat · rides on the river'),(62,44,'#bcd9ff','flows this way')])
panK='<div class="pan">'+crumb(['“river”','River'])+'<button class="ly"><span class="sw" style="background: #f0c987"></span>Boat</button></div>'
K=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(dust(W,H,120,8),W,H)+rv+chipsK+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'
 +left(panK,True)
 +seg('s')+'<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div></div>'
 +talk3('River',scope('The River itself, wherever it is used.'),[('me','Water flowing this way, fairly calm.'),('ai','Your line is the river’s path and its direction is the flow. It is water, running gently.'),('me','There’s a boat on it.'),('ai','The boat is part of the River and rides on it, so it comes along wherever the River is used. Double-click the boat to shape it or say how it behaves.')],'A little wider toward the end',pen=True)
 +'</div>')
open(R+'EntityParts.dc.html','w').write(page('Inside an entity that has parts',K,W,H).replace('<style>','<style>'+CSS3,1))

# L: no recording; a scene started by talking at a word
Ll=shell(dots(landscape()+dust(W,H,160,8),W,H),'boat','p',
 talk3('Boat',scope('This boat, as it is in this scene.'),[('me','Here the boat lifts on the wave and hangs for a moment.'),('ai','Started a scene at “wave”, as a copy of “ocean”. In it the boat rises with a crest and holds at the top. Everything else is as it was at “ocean”.')],'Then it drops'),
 bottom=words('wave',audio=False,extra='wave'))
open(R+'Words.dc.html','w').write(page('Words as the scenes',Ll,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# M: a new page
def riveronly(seed=21):
    random.seed(seed); o=[]
    for i in range(1500):
        t=random.random(); x=280+t*640
        y=560+math.sin(t*4.2)*46+t*-10+random.gauss(0,16)
        z=random.random(); o.append((x,y,0.7+z*1.5,0.25+z*0.6,'#bcd9ff'))
    return o
panM='<div class="pan"><button class="ly on"><span class="sw" style="background: #bcd9ff"></span>River</button></div>'
bodyM='Later, only the river is left. It lifts, and is a bird.'
Mm=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(riveronly()+dust(W,H,160,8),W,H)+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'+left(panM)+seg('p')+'<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
 +words('only',audio=False,pg=(2,3),body=bodyM)+'</div>'
 +talk3('',scope('Nothing selected. Talking here is about the whole scene.'),[('ai','A new page starts empty.'),('me','(pasted the river from page 1)'),('ai','That is the same river as on page 1, so it will carry on across the turn. Everything else on page 1 will leave when the story gets here.')],'Next: the river becomes a bird',pen=True)
 +'</div>')
open(R+'Page.dc.html','w').write(page('A new page',Mm,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# N: the recorder in its states
def state(label,inner):
    return '<div><div class="mut" style="font-size: 12px; margin-bottom: 8px">'+label+'</div><div class="wd" style="max-width: none; padding: 10px 16px">'+inner+'</div></div>'
Nn=('<div class="t" style="width: 760px; height: 640px; box-sizing: border-box; padding: 40px 48px; background: #0b0c0f; display: flex; flex-direction: column; gap: 26px">'
 '<div class="h" style="font-size: 20px; font-weight: 600">The recorder</div>'
 +state('Nothing recorded',rec_empty())
 +state('Recording',rec_recording())
 +state('Just after: timing the words',rec_timing())
 +state('Ready, with the menu open',rec_ready(False,0.18,menu=True))
 +'</div>')
open(R+'Recorder.dc.html','w').write(page('The recorder, in its states',Nn,760,640).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# O and P: atoms, a molecule's bucket, and expand / contract
ATOMS=[('Water','#6fb7ff'),('Green','#7fd68a'),('Ember','#ff8a4c'),('Earth','#c9a36b'),('Air','#dfe8f2'),('Gold','#f3d36b'),('Violet','#b89cff')]
def atompane(head,sel=None):
    rows=''.join('<button class="ly%s"><span class="sw" style="background: %s"></span>%s</button>'%(' on' if n==sel else '',c,n) for n,c in ATOMS)
    return '<div class="pan">'+head+rows+'<button class="ly" style="color: #a3a3ab">'+PLUS+'<span style="margin-left: 2px">New molecule</span></button></div>'
bucket=('<svg role="img" aria-label="A molecule shown as one large pale dot, with the seven molecules it is made of as small coloured dots around it" viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%">'
 '<circle cx="600" cy="330" r="150" fill="none" stroke="#2c2d34" stroke-width="1.5" stroke-dasharray="3 7"></circle>'
 '<circle cx="600" cy="330" r="74" fill="#f4f1ec" opacity="0.10"></circle><circle cx="600" cy="330" r="52" fill="#f4f1ec" opacity="0.22"></circle><circle cx="600" cy="330" r="34" fill="#f6f3ee"></circle>'
 +''.join('<circle cx="%.0f" cy="%.0f" r="9" fill="%s"></circle><path d="M%.0f %.0f L%.0f %.0f" stroke="%s" stroke-width="1" opacity="0.45"></path>'%(600+150*math.cos(-1.57+k*6.283/7),330+150*math.sin(-1.57+k*6.283/7),c,600+138*math.cos(-1.57+k*6.283/7),330+138*math.sin(-1.57+k*6.283/7),600+44*math.cos(-1.57+k*6.283/7),330+44*math.sin(-1.57+k*6.283/7),c) for k,(n,c) in enumerate(ATOMS))
 +'</svg>')
chipsO=''.join('<span class="chip" style="left: %d%%; top: %d%%; background: %s">%s</span>'%(x,y,c,t) for x,y,c,t in [(44,62,'#f6f3ee','all seven together')])
inb=''.join('<span style="display: inline-flex; align-items: center; gap: 6px; min-height: 32px; padding: 0 10px; border-radius: 16px; background: #1c1d22; border: 1px solid #2c2d34; font-size: 12px"><span class="sw" style="background: %s"></span>%s × 1</span>'%(c,n) for n,c in ATOMS)
Oo=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(dust(W,H,90,8),W,H)+bucket+chipsO+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'+atompane(crumb(['Molecules','Everything']))+'<span></span><button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
 '<div class="wd"><div class="mut" style="font-size: 12px; margin-bottom: 10px">In this molecule. Drag another molecule in from the list, or out to remove it.</div><div style="display: flex; flex-wrap: wrap; gap: 8px">'+inb+'</div></div></div>'
 +talk3('Everything',scope('A molecule, usable anywhere in the book.'),[('me','A molecule with everything in it.'),('ai','It has one of each of your seven simple molecules. Mixed, they come to a very pale warm white, which is the colour of everything in this book together.'),('me','Take the ember out.'),('ai','Without ember it turns a little cooler, toward pale blue-green. I’ve left ember in until you say.')],'Two parts water')
 +'</div>')
# Board O (the bucket) was dropped on 20 Nov: the arrows editor (board R) does the same job.
(lambda *_: None)(page('A molecule and its bucket',Oo,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

def spread(seed=31,n=1500):
    random.seed(seed); o=[]
    for i in range(n):
        nme,c=ATOMS[i%7]; z=random.random()
        o.append((270+random.random()*640,40+random.random()*520,1.0+z*1.3,0.45+z*0.5,c))
    return o
bodyP='<span class="mk on">Expand</span>. <span class="mk">Contract</span>. <span class="mk">Expand</span>. <span class="mk">Contract</span>.'
panP='<div class="pan"><button class="ly on"><span class="sw" style="background: #f6f3ee"></span>Everything, spread out</button></div>'
Pp=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(spread(),W,H)+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'+left(panP)+seg('p')+'<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
 +words('',audio=False,pg=(1,1),body=bodyP).replace('<b>The valley</b>','<b>Breathing</b>').replace('The valley is quiet. A river runs through it…','Expand. Contract. Expand. Contract.')+'</div>'
 +talk3('',scope('Nothing selected. Talking here is about the whole scene.'),[('me','At “Expand”, the one dot splits into everything we have, all over the frame.'),('ai','Done. At “Expand” every particle is its own dot, spread across the frame, each in its own colour. At “Contract” they all bind back into the single pale dot in the middle.'),('me','Use the same two scenes for the second “Expand” and “Contract”.'),('ai','Copied them. The four words now go: spread, one dot, spread, one dot.')],'Slower on the way in')
 +'</div>')
open(R+'Expand.dc.html','w').write(page('Expand and contract',Pp,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# Q: painting with a molecule
def hud(sel):
    rows=''.join('<button class="ly%s" style="min-height: 38px"><span class="sw" style="background: %s; width: 14px; height: 14px; border-radius: 7px"></span>%s</button>'%(' on' if n==sel else '',c,n) for n,c in MADE+MOLS)
    return ('<div class="pan" style="width: 176px; box-shadow: 0 16px 36px rgba(0,0,0,.55)"><h3>Paint with</h3>'+rows+'</div>')
bush=('<svg aria-hidden="true" viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" fill="none" stroke-linecap="round" stroke-linejoin="round">'
 '<path stroke="#7fd68a" stroke-width="4" d="M690 520 c -30 -8, -34 -40, -8 -50 c 4 -30, 44 -34, 56 -10 c 30 -8, 46 24, 26 44 c 6 20, -30 30, -50 20"></path>'
 '<circle cx="738" cy="528" r="5" fill="#7fd68a"></circle></svg>')
chipsQ=''.join('<span class="chip" style="left: %d%%; top: %d%%; background: %s">%s</span>'%(x,y,c,t) for x,y,c,t in [(57,69,'#7fd68a','being painted in Leaf')])
Qq=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(dust(W,H,200,8),W,H)+sk+bush+chipsQ+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'
 '<div style="display: flex; align-items: flex-start; gap: 10px">'+panel('')+penbtn(True,'#7accb1')+hud('Leaf')+'</div>'
 +seg('s')+'<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
 +words('river',audio=True)+'</div>'
 +talk3('',scope('Nothing selected. Talking here is about the whole scene.'),[('ai','You painted that in Leaf, so I’ve taken it as a plant: a bush, held at the foot, moving a little in your wind. Tell me if it’s something else.')],'A bush, yes. Make it rustle')
 +'</div>')
open(R+'Paint.dc.html','w').write(page('Painting with a molecule',Qq,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))

# R: molecules floating free, pointing at what they go into
COL=dict(MOLS+MADE)
POS={'Water':(335,420),'Green':(440,525),'Leaf':(455,350),'Earth':(640,530),'Ember':(770,470),'Wood':(675,385),'Air':(880,330),'Mist':(560,215),'Gold':(905,470),'Flame':(805,225),'Violet':(335,175),'Everything':(585,105)}
RAD={n:13 for n,_ in MOLS}; RAD.update({'Leaf':19,'Wood':19,'Mist':19,'Flame':19,'Everything':26})
EDG=[('Water','Leaf',''),('Green','Leaf','×2'),('Ember','Wood',''),('Earth','Wood','×2'),('Air','Mist',''),('Water','Mist',''),('Ember','Flame',''),('Gold','Flame',''),('Air','Flame',''),('Leaf','Everything',''),('Wood','Everything',''),('Mist','Everything',''),('Flame','Everything',''),('Violet','Everything','')]
g=('<svg role="img" aria-label="Twelve molecules floating on the canvas, with arrows from each to the molecules it goes into. Water and Green point to Leaf. Ember and Earth point to Wood. Air and Water point to Mist. Ember, Gold and Air point to Flame. Leaf, Wood, Mist, Flame and Violet point to Everything." viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" font-family="Inter,sans-serif">'
 '<defs><marker id="ah" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="#5a5b64"></path></marker>'
 '<marker id="ahon" viewBox="0 0 10 10" refX="9" refY="5" markerWidth="7" markerHeight="7" orient="auto-start-reverse"><path d="M0 0 L10 5 L0 10 z" fill="#ecebe6"></path></marker></defs>')
for a,b,lab in EDG:
    (x1,y1),(x2,y2)=POS[a],POS[b]; d=math.hypot(x2-x1,y2-y1); ux,uy=(x2-x1)/d,(y2-y1)/d
    sx,sy=x1+ux*(RAD[a]+6),y1+uy*(RAD[a]+6); ex,ey=x2-ux*(RAD[b]+9),y2-uy*(RAD[b]+9)
    on=(a=='Water')
    g+='<path d="M%.0f %.0f L%.0f %.0f" stroke="%s" stroke-width="%s" fill="none" marker-end="url(#%s)"></path>'%(sx,sy,ex,ey,'#ecebe6' if on else '#5a5b64','2' if on else '1.3','ahon' if on else 'ah')
    if lab: g+='<text x="%.0f" y="%.0f" fill="#d6d5cf" font-size="12" text-anchor="middle">%s</text>'%((sx+ex)/2-uy*14,(sy+ey)/2+ux*14+4,lab)
for n,(x,y) in POS.items():
    r=RAD[n]
    if n=='Water': g+='<circle cx="%d" cy="%d" r="%d" fill="none" stroke="#ecebe6" stroke-width="1.5"></circle>'%(x,y,r+7)
    g+='<circle cx="%d" cy="%d" r="%d" fill="%s" opacity="0.18"></circle><circle cx="%d" cy="%d" r="%d" fill="%s"></circle><text x="%d" y="%d" fill="%s" font-size="13" text-anchor="middle">%s</text>'%(x,y,r+8,COL[n],x,y,r,COL[n],x,y+r+22,'#ecebe6' if n in dict(MADE) else '#b4b4bc',n)
g+='</svg>'
USES=[('The valley',[('#bcd9ff','River',''),('#9fd6a5','Tree','5'),('#c7e08a','Grass','')]),('Only the river',[('#bcd9ff','River','')])]
usesR=''.join('<div style="font: 500 12px Inter,sans-serif; color: #8d8d96; padding: 14px 10px 4px">%s</div>'%pg+''.join('<button class="ly" style="min-height: 44px; gap: 10px" aria-label="Go to %s on the page %s"><span class="sw" style="background: %s"></span><span>%s</span>%s<span style="margin-left: auto; color: #8d8d96; display: inline-flex">'%(n,pg,c,n,('<span style="color: #a3a3ab; font-size: 12px">%s</span>'%k if k else ''))+CHEV_R+'</span></button>' for c,n,k in es) for pg,es in USES)
def _sl(label,val,pct): return ('<label style="display: flex; align-items: center; gap: 12px; min-height: 44px; padding: 0 10px; font: 400 13px Inter,sans-serif; color: #b4b4bc"><span style="width: 40px">%s</span>'
 '<input type="range" min="0" max="100" value="%d" aria-label="%s" style="flex: 1; accent-color: #ecebe6"></label>')%(label,pct,label)
sideR=('<div style="position: relative; width: 300px; flex: none; display: flex; flex-direction: column; gap: 2px; padding: 24px 16px; background: rgba(11,12,15,.84); border-left: 1px solid #22232a; box-sizing: border-box">'
 '<div class="h" style="font-size: 15px; font-weight: 600; padding: 0 10px 10px">Water</div>'
 '<div style="display: flex; align-items: center; gap: 10px; padding: 0 10px; min-height: 44px"><button aria-label="Pick a colour" style="width: 32px; height: 32px; border-radius: 16px; border: 2px solid #2c2d34; background: #6fb7ff; cursor: pointer; flex: none"></button>'
 '<input aria-label="Colour, as hex" value="#6FB7FF" style="flex: 1; min-width: 0; height: 36px; padding: 0 10px; border-radius: 8px; border: 1px solid #2c2d34; background: #16171b; color: #ecebe6; font: 400 13px ui-monospace,Menlo,monospace"></div>'
 +usesR+'</div>')
def _rw(n,c): return '<button class="ly%s" style="min-height: 38px"><span class="sw" style="background: %s"></span>%s</button>'%(' on' if n=='Water' else '',c,n)
def _hd(t): return '<div style="font: 500 12px Inter,sans-serif; color: #8d8d96; padding: 10px 10px 2px">%s</div>'%t
rowsR=''.join(_rw(n,c) for n,c in MADE+MOLS)
panR='<div class="pan"><button class="ly" style="min-height: 44px; gap: 8px" aria-label="Back to the scene"><span style="display: inline-flex; color: #ecebe6">'+CHEV_L+'</span><span style="font: 500 13px Inter,sans-serif">Molecules</span></button>'+rowsR+'<button class="ly" style="min-height: 38px; color: #a3a3ab">'+PLUS+'<span style="margin-left: 2px">New molecule</span></button></div>'
inR=''.join('<span style="display: inline-flex; align-items: center; gap: 6px; min-height: 32px; padding: 0 10px; border-radius: 16px; background: #1c1d22; border: 1px solid #2c2d34; font-size: 12px"><span class="sw" style="background: %s"></span>%s</span>'%(COL[n],t) for n,t in [('Green','Green × 2'),('Water','Water × 1')])
Rr=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'+dots(dust(W,H,70,8),W,H)+g+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 16px; padding: 24px; min-width: 0">'
 '<div style="display: flex; justify-content: space-between; align-items: flex-start; gap: 16px">'+panR+'<span></span><button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'
 '<span></span></div>'
 +sideR
 +'</div>')
open(R+'Graph.dc.html','w').write(page('Molecules, floating free',Rr,W,H).replace('<style>','<style>'+CSS3+WCSS+RCSS,1))
