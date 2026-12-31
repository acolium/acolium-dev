(()=>{ let n=0; const f=x=>{try{return x}finally{n++}}; for(let i=0;i<200000;i++) f(i); return n; })()
