"""Can the direct light of lamps be taken out of the baked light of walls? openspec/changes/ray-tracing/design.md. Holds no game data.

python3 -P tools/light-study/direct_share.py "<folder that contains hl2>" 1500 d1_trainstation_01 d1_canals_01 ...

One sample in the middle of faces taken at random: worked out direct light of the constant lamps, with shadows of
walls, divided by the baked light. Quantiles 5, 25, 50, 75, 95%. Above 1 more is taken out than there is.
Left out: faces turned to the sun (shaded or not), dark samples, displacements. Shadows of models are not seen.
"""
import sys,os,random,struct,math,multiprocessing,statistics
R=os.path.dirname(os.path.abspath(__file__)); sys.path[:0]=[R,os.path.join(R,'..','model-study')]
from check_light import *
from detail_shadows import crosses, walls
U=struct.unpack_from
def one(name):
    m=Map(Game(sys.argv[1]),'maps/%s.bsp'%name)
    d=m.data; start=lambda l:m.lumps[l][0]; ls=[l for l in lamps(m) if l.style==0]; w=walls(m); random.seed(5); out=[]; sunny=dark=0
    faces=list(range(m.lumps[7][1]//56)); random.shuffle(faces)
    for face in faces:
        plane,side,_,edge,edges,info,bent,_,*styles,light,_,s0,t0,W,H=U("<HBBihhhh4Bif4i",d,start(7)+56*face)
        if bent>=0 or light<0 or styles[0]!=0 or info<0: continue
        *n,far=U("<4f",d,start(1)+20*plane)
        *_,a,b,c,e,f,g_,k,i,flags,_=U("<16f2i",d,start(6)+72*info)
        if flags&0x400 or abs(dot((a,b,c),(f,g_,k)))>1e-4: continue
        cs=[]
        for q in U("<%di"%edges,d,start(13)+4*edge): cs.append(U("<3f",d,start(3)+12*U("<2H",d,start(12)+4*abs(q))[q<0]))
        mid=[sum(p[x] for p in cs)/edges for x in range(3)]
        s,t=round(dot((a,b,c),mid)+e)-s0,round(dot((f,g_,k),mid)+i)-t0
        if not(0<=s<=W and 0<=t<=H): continue
        ds,dt=s+s0-dot((a,b,c),mid)-e,t+t0-dot((f,g_,k),mid)-i
        p=[mid[x]+ds*(a,b,c)[x]/dot((a,b,c),(a,b,c))+dt*(f,g_,k)[x]/dot((f,g_,k),(f,g_,k))+n[x] for x in range(3)]
        maps=4 if flags&0x800 else 1
        r,G,B,pw=U("<3Bb",d,start(8)+light+4*(t*(W+1)+s)); baked=(r+G+B)*2.0**pw
        if baked<6: dark+=1; continue
        direct=0; edgecase=False
        for l in ls:
            if l.kind==SKY: continue
            if l.kind==SUN:
                way=[-x for x in l.look]; share=1; end=[p[x]+way[x]*20000 for x in range(3)]
            else:
                way,share=l.light(p); end=[l.place[x]+(l.look[x] if l.kind==0 else 0) for x in range(3)]
            v=255*share*max(0,dot(way,n))*sum(l.color)
            if v<0.01*baked: continue
            if l.kind==SUN: direct=None; break
            if blocked(m,p,end) or any(crosses(b,p,end) for b in w): continue
            direct+=v
        if direct is None: sunny+=1; continue
        out.append(direct/baked)
        if len(out)>=int(sys.argv[2]): break
    out.sort(); q=lambda x:out[int((len(out)-1)*x)]
    return name,len(out),'towards the sun, left out: %d'%sunny,'too dark, left out: %d'%dark,[round(q(x),2) for x in (.05,.25,.5,.75,.95)],'over 1.05: %.1f%%'%(100*sum(x>1.05 for x in out)/len(out)),'over 1.25: %.1f%%'%(100*sum(x>1.25 for x in out)/len(out)),'over 0.02: %.0f%%'%(100*sum(x>.02 for x in out)/len(out))
if __name__=='__main__':
    with multiprocessing.Pool(2) as pool:
        for r in pool.imap_unordered(one,sys.argv[3:]): print(*r,flush=True)
