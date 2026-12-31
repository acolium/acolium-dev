(()=>{ const a=[1,2,3,4,5,6,7,8]; let n=0; for(let i=0;i<60000;i++) n+=(a.every(x=>x>0)?1:0)+a.indexOf(7)+a.lastIndexOf(2); return n; })()
