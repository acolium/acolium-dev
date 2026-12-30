(()=>{ const a=Array.from({length:60},(_, i)=>({k:'g'+i%5,v:i})); let n=0; for(let i=0;i<3000;i++){const r=a.reduce((m,x)=>{(m[x.k]??=[]).push(x.v);return m},{}); n+=r.g3.length} return n; })()
