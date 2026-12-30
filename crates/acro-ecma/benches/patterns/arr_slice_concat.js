(()=>{ const a=[1,2,3,4,5,6,7,8]; let n=0; for(let i=0;i<80000;i++) n+=a.slice(2,6).concat(a).length; return n; })()
