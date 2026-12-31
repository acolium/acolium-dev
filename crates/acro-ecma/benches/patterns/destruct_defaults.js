(()=>{ const f=({a=1,b=2,c:{d=3}={}}={})=>a+b+d; const o=[{},{a:5},{c:{d:1}},undefined]; let n=0; for(let i=0;i<150000;i++) n+=f(o[i&3]); return n; })()
