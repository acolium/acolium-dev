(()=>{ const w=['pear','apple','fig','plum']; let n=0; for(let i=0;i<30000;i++) n+=w[i&3].localeCompare(w[(i+1)&3]); return n; })()
