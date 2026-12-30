(()=>{ let n=0; for(let i=0;i<300;i++){const a=Array.from({length:100},(_, j)=>(j*7919+i)%101); a.sort((x,y)=>x-y); n+=a[3]} return n; })()
