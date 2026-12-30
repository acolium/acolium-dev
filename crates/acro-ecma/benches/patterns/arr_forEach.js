(()=>{ const a=Array.from({length:100},(_, i)=>i); let n=0; for(let i=0;i<4000;i++) a.forEach((x,j)=>{n+=x*j}); return n; })()
