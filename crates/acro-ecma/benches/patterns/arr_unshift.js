(()=>{ let n=0; for(let i=0;i<20000;i++){const a=[]; for(let j=0;j<10;j++) a.unshift(j); n+=a[0]} return n; })()
