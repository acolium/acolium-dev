(()=>{ function f(){let s=0; for(let i=0;i<arguments.length;i++) s+=arguments[i]; return s} let n=0; for(let i=0;i<100000;i++) n+=f(1,2,3); return n; })()
