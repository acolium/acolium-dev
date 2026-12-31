(()=>{ let n=0; for(let i=0;i<20000;i++) n+=new Date(i*86400000).toISOString().length; return n; })()
