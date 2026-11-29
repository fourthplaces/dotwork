import random, math, json
src=open('/home/claude/pstudio/gen/make.py').read()
exec(src[:src.index('W,H=1280,800')])
W,H=1280,800
def dots(pts,w,h):
    c=''.join('<circle cx="%.1f" cy="%.1f" r="%.2f" opacity="%.2f" fill="%s"></circle>'%p for p in pts)
    return '<svg aria-hidden="true" viewBox="0 0 %d %d" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%%; height: 100%%">%s</svg>'%(w,h,c)
def river(w,h,n,seed,keep=1.0):
    random.seed(seed); out=[]
    rx,ry,rr=0.5*w,0.42*h,0.06*h
    for i in range(n):
        t=random.random(); x=-0.05*w+t*1.1*w
        y=0.2*h+t*0.42*h+math.sin(t*5)*0.05*h+random.gauss(0,0.055*h)
        d=math.hypot(x-rx,y-ry)
        if d<rr*1.5:
            a=math.atan2(y-ry,x-rx); x=rx+math.cos(a)*rr*1.55; y=ry+math.sin(a)*rr*1.55
        if random.random()>keep: continue
        z=random.random(); out.append((x,y,0.7+z*1.6,0.25+z*0.6,'#bcd9ff'))
    for i in range(int(180*keep)):
        a=random.random()*6.283; r=rr*math.sqrt(random.random())
        out.append((rx+math.cos(a)*r,ry+math.sin(a)*r*0.9,1.3,0.7,'#8d94a3'))
    for i in range(int(26*keep)):
        out.append((0.3*w+random.gauss(0,5),0.335*h+random.gauss(0,3),1.3,0.9,'#f0c987'))
    return out
def swirl(w,h,n,seed):
    random.seed(seed); out=[]
    for i in range(n):
        r=abs(random.gauss(0,0.16*h))+6; a=random.random()*6.283+r*0.03
        z=random.random()
        out.append((0.66*w+math.cos(a)*r*1.2,0.4*h+math.sin(a)*r*0.8-r*0.25,0.7+z*1.5,0.2+z*0.6,'#d9c7ff'))
    return out
def dust(w,h,n,seed):
    random.seed(seed); return [(random.random()*w,random.random()*h,0.5+random.random()*0.9,0.08+random.random()*0.2,'#e9e6dc') for i in range(n)]

CSS+='''
.sc{flex:none;width:176px;min-height:84px;box-sizing:border-box;text-align:left;padding:10px 12px;border-radius:10px;border:1px solid #2c2d34;background:rgba(21,22,26,.86);color:#ecebe6;cursor:pointer;display:flex;flex-direction:column;gap:6px;font-family:Inter,sans-serif}
.sc.on{border-color:#ecebe6;background:rgba(35,37,44,.95)}
.sc b{font:600 13px 'Space Grotesk',Inter,sans-serif}
.sc span{font-size:12px;line-height:1.35;color:#b4b4bc}
.sc i{font-style:normal;font-size:11px;color:#a3a3ab;margin-top:auto}
.add{flex:none;width:64px;min-height:84px;border-radius:10px;border:1px dashed #4a4b53;background:none;color:#ecebe6;cursor:pointer;display:flex;align-items:center;justify-content:center}
.flow{flex:none;width:28px;display:flex;align-items:center;justify-content:center;color:#6f7079}
'''
PLUS='<svg aria-hidden="true" width="18" height="18" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.6" stroke-linecap="round"><path d="M8 3v10M3 8h10"></path></svg>'
PEN='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M11 2.5 13.5 5 5.5 13l-3 .5.5-3z"></path></svg>'
CLIP='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M13 7.5 8 12.5a3 3 0 0 1-4.2-4.2l5-5a2 2 0 0 1 2.8 2.8l-5 5a1 1 0 0 1-1.4-1.4L9.5 5.5"></path></svg>'
ARROW='<svg aria-hidden="true" width="16" height="16" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round"><path d="M2 8h11"></path><path d="M9.5 4.5 13 8l-3.5 3.5"></path></svg>'
scenes=[('1','Stream','A stream gathers out of the dark and splits in two.','18s'),('2','River and rock','A river runs around a rock. A leaf comes down and is gone.','14s'),('3','Storm','It tightens and turns on itself.','12s'),('4','Smoke','Only smoke, thinning.','10s')]
def strip(on,head=None):
    out='<div style="display: flex; align-items: stretch; gap: 0; overflow-x: auto; padding-bottom: 2px">'
    for i,(n,name,d,t) in enumerate(scenes):
        if i: out+='<span style="flex: none; width: 10px"></span>'
        out+='<button class="sc%s"><b>%s</b><span>%s</span></button>'%(' on' if n==on else '',name,d)
    out+='<span class="flow"></span><button class="add" aria-label="Add a scene">'+PLUS+'</button></div>'
    return out
def bar(pct):
    return ('<div style="display: flex; align-items: center; gap: 14px">'
    '<button class="ico go" aria-label="Play all scenes">'+PLAY+'</button>'
    '<button class="ico" aria-label="Play this scene again">'+BACK+'</button>'
    '<div style="position: relative; flex: 1; height: 4px; border-radius: 2px; background: #2a2b31"><div style="width: %d%%; height: 100%%; border-radius: 2px; background: #ecebe6"></div></div>'
    '<button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>')%pct
def talk(title,msgs,box,pen=False):
    m=''.join('<div class="t %s">%s</div>'%(k,v) for k,v in msgs)
    return ('<div style="position: relative; width: 360px; flex: none; display: flex; flex-direction: column; gap: 16px; padding: 24px; background: rgba(11,12,15,.8); border-left: 1px solid #22232a; box-sizing: border-box">'
    '<div class="h" style="font-size: 15px; font-weight: 600">'+title+'</div>'
    '<div style="display: flex; flex-direction: column; gap: 12px; flex: 1; min-height: 0; overflow: hidden">'+m+'</div>'
    '<div style="display: flex; gap: 8px; align-items: flex-end"><div style="flex: 1"><label class="t mut" for="say" style="font-size: 12px; display: block; margin-bottom: 6px">Say what should happen in this scene</label>'
    '<textarea id="say" class="box" rows="2">'+box+'</textarea></div></div>'
    '<div style="display: flex; gap: 8px; align-items: center"><button class="ico'+(' go' if pen else '')+'" aria-label="Draw on the scene">'+PEN+'</button><button class="ico" aria-label="Attach a sketch">'+CLIP+'</button><span style="flex: 1"></span><button class="ico go" aria-label="Send">'+SEND+'</button></div></div>')

D=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'
 +dots(river(W,H,1000,7)+dust(W,H,240,8),W,H)+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: flex-end; gap: 18px; padding: 32px; min-width: 0">'
 +'<div style="display: flex; justify-content: flex-end"><button class="ico" aria-label="Show what the AI wrote">'+CODE+'</button></div>'+strip('2')+'</div>'
 +talk('River and rock',[('me','<span style="display: flex; gap: 10px; align-items: center; margin-bottom: 8px"><span role="img" aria-label="An attached sketch of a river bend" style="flex: none; width: 64px; height: 48px; border-radius: 6px; background: #3a3d47; display: inline-flex; align-items: center; justify-content: center; font-size: 10px; color: #cfd0d6">sketch</span><span class="mut" style="font-size: 12px">river-bend.png</span></span>A river like my sketch. There is a rock in it and the water goes around.'),('ai','I took the bend from your sketch as a path, and a rock where yours is. A river of 9,000 runs along it and the flow bends around the rock of 1,200.'),('me','A leaf comes down, catches behind the rock for a moment, and is gone.'),('ai','Added a leaf, carried by the river. When it leaves the frame another comes down. I can’t yet make it wait behind the rock; it follows the flow there.')],'Make the river slower')
 +'</div>')
open(R+'Scenes.dc.html','w').write(page('Scenes, and talking about one',D,W,H))

E=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'
 +dots(river(W,H,1000,7,keep=0.45)+swirl(W,H,520,11)+dust(W,H,240,8),W,H)+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: flex-end; gap: 18px; padding: 32px; min-width: 0">'
 '<div class="mut" style="font-size: 13px">Storm was just chosen. The river is letting go.</div>'
 +strip('3')+'</div></div>')
open(R+'Between.dc.html','w').write(page('Just after choosing another scene',E,W,H))

strokes=('<svg role="img" aria-label="Pen strokes drawn over the scene: a curving line with an arrowhead, and a rough circle" viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" fill="none" stroke="#f0c987" stroke-width="3" stroke-linecap="round" stroke-linejoin="round">'
 '<path d="M40 210 C 180 180, 300 330, 420 350 S 600 250, 700 330 S 820 520, 900 560"></path>'
 '<path d="M872 566 900 560 888 534"></path>'
 '<path d="M585 300 C 560 262, 640 240, 672 268 S 690 340, 640 352 S 580 340, 585 300"></path>'
 '</svg>')
F=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'
 +dots(dust(W,H,520,8),W,H)+strokes+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 18px; padding: 32px; min-width: 0">'
 '<div style="display: flex; gap: 8px; align-items: center"><span class="mut" style="font-size: 13px; margin-right: 6px">Drawing on the scene</span><button class="btn">Undo</button><button class="btn">Clear</button></div>'
 +strip('2')+'</div>'
 +talk('River and rock',[('ai','Nothing here yet. Tell me what you want to see, or draw it.')],'The river goes like this, with a rock here',pen=True)
 +'</div>')
open(R+'Draw.dc.html','w').write(page('Drawing on the scene',F,W,H))

# G: doodles labelled as layers
CSS2='''
.ly{display:flex;align-items:center;gap:10px;width:100%;min-height:44px;padding:0 12px;border-radius:8px;border:1px solid transparent;background:none;color:#ecebe6;font:400 13px Inter,sans-serif;text-align:left;cursor:pointer}
.ly.on{background:rgba(35,37,44,.95);border-color:#ecebe6}
.ly small{margin-left:auto;color:#a3a3ab;font-size:12px}
.sw{width:10px;height:10px;border-radius:5px;flex:none}
.chip{position:absolute;font:500 11px Inter,sans-serif;color:#0b0c0f;border-radius:10px;padding:2px 8px;white-space:nowrap}
'''
def tree(x,y,s,col,w=2.5):
    return ('<g stroke="%s" stroke-width="%s"><path d="M%d %d L%d %d"></path><path d="M%d %d c -%d -%d, -%d -%d, 0 -%d c %d -%d, %d %d, %d %d c %d %d, -%d %d, -%d 0"></path></g>'
            %(col,w,x,y,x+2,y-int(46*s), x+2,y-int(46*s), int(26*s),int(4*s),int(30*s),int(40*s),int(48*s), int(22*s),int(18*s),int(44*s),int(6*s),int(30*s),int(34*s), int(4*s),int(16*s),int(14*s),int(18*s),int(30*s)))
layers=[('mountains','#9aa3b5','Mountains','1'),('wind','#d9c7ff','Wind','2'),('birds','#f4f1e8','Birds','3'),('trees','#9fd6a5','Trees','5'),('river','#bcd9ff','Water flowing','1'),('bank','#d8b98a','Riverbank','1'),('grass','#c7e08a','Grass','1')]
sv=('<svg role="img" aria-label="Doodles on the scene: mountains, wind arrows, three birds, five trees with one selected, a river with an arrow, its bank, and grass" viewBox="0 0 1280 800" preserveAspectRatio="xMidYMid slice" style="position: absolute; inset: 0; width: 100%; height: 100%" fill="none" stroke-linecap="round" stroke-linejoin="round">'
 '<path stroke="#9aa3b5" stroke-width="2.5" d="M230 250 L330 150 L390 205 L470 110 L560 215 L640 170 L730 255"></path>'
 '<g stroke="#d9c7ff" stroke-width="2.5"><path d="M250 320 c 40 -18, 60 18, 100 0 s 60 -18, 100 0"></path><path d="M438 308 450 320 436 330"></path><path d="M300 372 c 34 -14, 52 14, 86 0"></path><path d="M375 362 386 372 373 381"></path></g>'
 '<g stroke="#f4f1e8" stroke-width="2.5"><path d="M620 120 l12 10 l12 -10"></path><path d="M672 96 l10 8 l10 -8"></path><path d="M706 140 l10 8 l10 -8"></path></g>'
 +tree(300,560,1.0,'#9fd6a5')+tree(372,540,0.8,'#9fd6a5')+tree(470,575,1.15,'#ffffff',3.2)+tree(760,470,0.75,'#9fd6a5')+tree(820,490,0.9,'#9fd6a5')+
 '<rect x="424" y="492" width="100" height="96" rx="8" stroke="#ffffff" stroke-width="1.2" stroke-dasharray="5 5"></rect>'
 '<g stroke="#bcd9ff" stroke-width="3"><path d="M150 610 C 300 590, 420 690, 560 660 S 760 560, 880 600"></path><path d="M852 580 880 600 850 612"></path></g>'
 '<path stroke="#d8b98a" stroke-width="2.5" d="M140 646 C 290 630, 410 728, 560 700 S 770 600, 890 640"></path>'
 '<g stroke="#c7e08a" stroke-width="2.2"><path d="M560 590 l3 -16 M572 592 l-2 -18 M584 590 l4 -15 M598 593 l0 -17 M612 590 l-3 -15 M626 592 l4 -16 M640 590 l-1 -17 M654 592 l3 -15"></path></g>'
 '</svg>')
chips=''.join('<span class="chip" style="left: %d%%; top: %d%%; background: %s">%s</span>'%(x,y,c,t) for x,y,c,t in [(45,11,'#9aa3b5','mountains'),(17,36,'#d9c7ff','wind'),(57,10,'#f4f1e8','birds'),(40,58,'#ffffff','tree 3'),(70,72,'#bcd9ff','water'),(70,82,'#d8b98a','bank'),(52,69,'#c7e08a','grass')])
lys=''.join('<button class="ly%s"><span class="sw" style="background: %s"></span>%s<small>%s</small></button>'%(' on' if k=='trees' else '',c,n,cnt) for k,c,n,cnt in layers)
G=('<div class="t" style="position: relative; width: 100%; min-height: 800px; background: #0b0c0f; overflow: hidden; display: flex">'
 +dots(dust(W,H,260,8),W,H)+sv+chips+
 '<div style="position: relative; flex: 1; display: flex; flex-direction: column; justify-content: space-between; gap: 18px; padding: 32px; min-width: 0">'
 '<div style="width: 208px; padding: 8px; border-radius: 12px; background: rgba(15,16,20,.88); border: 1px solid #22232a; display: flex; flex-direction: column; gap: 2px"><div class="mut" style="font-size: 12px; padding: 6px 12px">Layers</div>'+lys+'</div>'
 +strip('2')+'</div>'
 +talk('Trees › tree 3',[('me','These are trees.'),('ai','Five trees. I’ll make each from a realistic tree, placed and sized as you drew them, and they will sway a little in your wind.'),('me','This one should blow just ever so slightly more than the others.'),('ai','Tree 3 now catches the wind a little more. The other four are unchanged.')],'And later, this one falls down',pen=True)
 +'</div>')
open(R+'Layers.dc.html','w').write(page('Doodles, labelled as layers',G,W,H).replace('<style>','<style>'+CSS2,1))
