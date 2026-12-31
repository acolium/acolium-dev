(()=>{ const a=Array.from({length:100},(_, i)=>i); let n=0; for(let i=0;i<3000;i++) n+=a.map(x=>x*2).filter(x=>x%3==0).reduce((p,c)=>p+c,0); return n; })()
