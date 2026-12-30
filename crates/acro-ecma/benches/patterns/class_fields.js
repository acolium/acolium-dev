(()=>{ class P{a=1;b=2;c=[];d={}; static s=1} let n=0; for(let i=0;i<80000;i++) n+=new P().b; return n; })()
