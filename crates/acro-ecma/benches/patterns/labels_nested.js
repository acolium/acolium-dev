(()=>{ let n=0; o: for(let i=0;i<30000;i++) for(let j=0;j<20;j++){if(j===10) continue o; n+=j} return n; })()
