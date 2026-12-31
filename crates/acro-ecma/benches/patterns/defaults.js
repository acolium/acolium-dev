(()=>{ const f=(a,b=2,c=b+1)=>a+b+c, g=([x=1,y=2]=[])=>x+y; let n=0; for(let i=0;i<150000;i++){ n+=f(i)+f(i,1)+f(i,1,2)+g([i]); } return n; })()
