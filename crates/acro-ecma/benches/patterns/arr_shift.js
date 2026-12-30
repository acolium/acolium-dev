(()=>{ const q=[1,2,3,4,5,6,7,8]; let n=0; for(let i=0;i<200000;i++){q.push(i); n+=q.shift()} return n; })()
