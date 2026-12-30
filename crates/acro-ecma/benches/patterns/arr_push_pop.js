(()=>{ const a=[]; for(let i=0;i<300000;i++){a.push(i); if(i%3===0) a.pop()} return a.length; })()
