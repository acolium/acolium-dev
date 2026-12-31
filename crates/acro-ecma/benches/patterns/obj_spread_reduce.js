(()=>{ const u=[{n:'a',r:1},{n:'b',r:2},{n:'c',r:3}]; let n=0; for(let i=0;i<40000;i++) n+=Object.keys(u.reduce((a,x)=>({...a,[x.n]:x.r}),{})).length; return n; })()
