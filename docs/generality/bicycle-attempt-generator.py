import math
def P(n,k,rel,on,**s):
    a=", ".join(f"{x}: {round(v,2) if isinstance(v,float) else v}" for x,v in s.items())
    return f"  {n}: {k}({a})" + (f" {rel} {on}" if rel else "")
def arc(L,deg):
    x=math.radians(abs(deg))+1e-6; return round(L*x/math.sin(x),2)
def ray(n,on,ang,L,thick,color,F=90,B=270):
    """a bar from a hub, ang clockwise from up; F, B: where this hub's front and back really point"""
    ang%=360
    if ang>=310: ang-=360
    if ang<=50: rel,sg,d="on top of",1,ang
    elif ang<=180: rel,sg,d="on front of",-1,ang-F
    else: rel,sg,d="on back of",1,ang-B
    d=max(-80,min(80,d*1.1))
    return P(n,"limb",rel,on,long=max(0.05,arc(L,d)),thick=thick,curl=round(sg*2*math.radians(d),2),color=color)
def wheel(p,hub,ph,F,B,R=0.35,stay="mustard",spoke="sand",rim="wine",n=12,th=0.015):
    q=R/0.35
    o=[P(p+"stay","limb","on top of",hub,long=R-0.02,thick=0.03*q,curl=0,color=stay)]
    for i in range(n):
        o.append(ray(f"{p}{i}",hub,(i*360/n+ph)%360,R,th,spoke,F,B))
    A=0.92*R/0.35
    o+=[P(p+"rima","limb","on front of",p+"stay",long=A,thick=0.05*q,curl=-3,color=rim),
        P(p+"rimb","limb","on back of",p+"stay",long=A,thick=0.05*q,curl=-3,color=rim),
        P(p+"lug","blob","on top of",p+"stay",long=0.18*q,tall=0.07*q,wide=0.07*q,color=rim)]
    return o
def arm(n,on,ang,L,th,color):
    ang%=360
    if ang==180: return P(n,"blob","under",on,long=max(0.05,th),tall=float(L),wide=max(0.05,th),color=color)
    return ray(n,on,ang,L,th,color)
def wings(kind,c):
    if kind=="folded":
        return [P("cloth","limb","on back of","spar",long=0.8,thick=0.12,curl=0.4,count=4,color="cream"),
                P("ribs","limb","on back of","spar",long=0.95,thick=0.03,curl=0.4,count=4,color="wine")]
    n=6; L,W=1.35,0.7
    if isinstance(c,tuple): c,L,W=c
    return [P("arms","limb","on","spar",long=0.2,thick=0.04,curl=float(c),count=n,color="wine"),
            P("cloth","blob","on top of","arms",long=W,tall=L,wide=0.05,color="cream"),
            P("ribs","blob","on top of","arms",long=0.05,tall=round(L*1.1,2),wide=0.08,color="wine")]
def bike(name,ph=0,crank=0,wing="leaf",c=0.5,size=1.5,pole=0,nose=False):
    o=[f"make {name} {{",f"  size: {size}",
       P("body","slug",None,None,long=1.1,thick=0.05,lift=0.75 if nose else 0.6,color="mustard")]
    if pole: o.append(P("pole","limb","under","body",long=pole,thick=0.01,curl=0,color="sky"))
    o+=[P("hub","blob","on back of","body",long=0.1,tall=0.1,wide=0.14,color="ink")]
    o+=wheel("r","hub",ph,90,262)
    o+=[P("fork","limb","on front of","body",long=0.6 if nose else 0.8,thick=0.05,curl=-0.9 if nose else -1.3,color="mustard"),
        P("axle","blob","on top of","fork",long=0.1,tall=0.1,wide=0.14,color="ink")]
    o+=wheel("q","axle",ph,110,281)
    o+=[P("post","limb","on top of","body",long=0.4,thick=0.05,curl=0,color="mustard"),
        P("spar","blob","on top of","post",long=0.9,tall=0.07,wide=0.1,color="mustard"),
        P("saddle","blob","on top of","spar",long=0.32,tall=0.09,wide=0.16,color="ink"),
        P("stem","blob","on front of","body",long=0.07,tall=0.14,wide=0.07,color="mustard"),
        P("bar","limb","on","stem",long=0.3,thick=0.035,curl=0.8,count=2,color="ink"),
        P("gear","blob","under","body",long=0.18,tall=0.18,wide=0.12,color="wine"),
        arm("arma","gear",crank,0.17,0.03,"ink"), arm("armb","gear",crank+180,0.17,0.03,"ink"),
        P("peda","blob","on top of" ,"arma",long=0.13,tall=0.05,wide=0.14,color="sand"),
        P("pedb","blob","under" if (crank+180)%360==180 else "on top of","armb",long=0.13,tall=0.05,wide=0.14,color="sand"),
        P("chaina","limb","on back of","gear",long=0.5,thick=0.02,curl=0.15,color="ink"),
        P("chainb","limb","on back of","gear",long=0.5,thick=0.02,curl=-0.15,color="ink")]
    o+=wings(wing,c)
    o+=[P("lamp","eyes","on front of","stem",size=0.02,apart=0.1),"}"]
    return "\n".join(o)+"\n"
def gears(name,k,size=3,pole=0,q=3.0,n=4):
    ph=k*30/n; crank=180/n*k
    o=[f"make {name} {{",f"  size: {size}",
       P("gear","blob",None,None,long=0.27*q,tall=0.27*q,wide=0.1*q,color="wine")]
    if pole: o.append(P("pole","limb","under","gear",long=pole,thick=0.01,curl=0,color="sky"))
    for side,rel in (("a","on top of"),("b","under")):
        prev="gear"
        for i in range(9):
            o.append(P(f"link{side}{i}","blob",rel if i==0 else "on back of",prev,long=max(0.05,0.075*q*(k+1)/n) if i==0 else 0.075*q,tall=0.045*q,wide=0.05*q,color="ink" if i%2==0 else "cream"))
            prev=f"link{side}{i}"
    o+=[P("stay","limb","on back of","gear",long=0.68*q,thick=0.045*q,curl=0.1,color="mustard"),
        P("hub","blob","on top of","stay",long=0.12*q,tall=0.12*q,wide=0.15*q,color="ink")]
    o+=wheel("r","hub",ph,90,262,R=0.35*q,th=0.012*q)
    o+=[P("post","limb","on top of","gear",long=0.95*q,thick=0.05*q,curl=-0.4,color="mustard"),
        P("tube","limb","on front of","gear",long=0.95*q,thick=0.05*q,curl=1.4,color="mustard"),
        arm("arma","gear",crank,0.27*q,0.035*q,"ink"), arm("armb","gear",crank+180,0.27*q,0.035*q,"ink"),
        P("peda","blob","on top of","arma",long=0.15*q,tall=0.04*q,wide=0.17*q,color="sand"),
        P("pedb","blob","under" if (crank+180)%360==180 else "on top of","armb",long=0.15*q,tall=0.04*q,wide=0.17*q,color="sand")]
    o+=[P("bolt","eyes","on front of","gear",size=0.02,apart=0.1),"}"]
    return "\n".join(o)+"\n"
class Film:
    def __init__(s,title,seed=3): s.t=f'film "{title}" {{ seed: {seed} }}\n\n'; s.now=0; s.k=0; s.T=[]
    def shot(s,cam,d,*lines,at=None):
        s.k+=1; s.t+=f"shot s{s.k} for {d:g}s {{\n  camera: {cam}\n"+"".join("  "+l+"\n" for l in lines)+"}\n"
        if at is not None:
            for a in (at if isinstance(at,(list,tuple)) else [at]): s.T.append(round(s.now+a,3))
        s.now+=d
