(()=>{ const a=Array.from({length:50},(_, i)=>i); let n=0; for(let i=0;i<80000;i++){a.splice(i%40,1); a.splice(i%30,0,i); n+=a.length} return n; })()
