(()=>{ let a=1,b=2; for(let i=0;i<150000;i++){[a,b]=[b,a+1]} return a+b; })()
