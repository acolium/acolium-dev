(()=>{ const a=Array.from({length:60},(_, i)=>i*3); let n=0; for(let i=0;i<150000;i++) if(a.includes(i%180)) n++; return n; })()
