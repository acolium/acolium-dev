(()=>{ const a=Array.from({length:50},(_, i)=>({id:i})); let n=0; for(let i=0;i<20000;i++) n+=a.find(x=>x.id===i%50).id+a.findIndex(x=>x.id===25)+(a.some(x=>x.id===40)?1:0); return n; })()
