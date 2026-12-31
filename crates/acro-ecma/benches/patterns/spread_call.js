(()=>{ const f=(a,b,c)=>a+b+c, v=[1,2,3]; let n=0; for(let i=0;i<150000;i++) n+=f(...v); return n; })()
