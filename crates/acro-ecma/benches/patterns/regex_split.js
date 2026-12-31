(()=>{ let n=0; for(let i=0;i<20000;i++) n+='a, b;c  d'.split(/[,; ]+/).length; return n; })()
