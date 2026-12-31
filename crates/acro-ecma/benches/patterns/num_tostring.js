(()=>{ let n=0; for(let i=0;i<60000;i++) n+=(i).toString(16).length+(i*0.1).toString().length; return n; })()
