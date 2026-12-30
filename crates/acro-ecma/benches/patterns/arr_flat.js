(()=>{ const a=[[1,2],[3,[4]],5]; let n=0; for(let i=0;i<40000;i++) n+=a.flat().length+a.flatMap(x=>x).length; return n; })()
