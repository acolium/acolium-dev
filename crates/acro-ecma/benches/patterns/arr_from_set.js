(()=>{ let n=0; for(let i=0;i<20000;i++) n+=[...new Set([1,2,3,2,1,i])].length; return n; })()
