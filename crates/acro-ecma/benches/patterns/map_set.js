(()=>{ let n=0; for(let j=0;j<300;j++){const m=new Map,s=new Set; for(let i=0;i<200;i++){m.set(i,i);s.add(i&31)} for(const [k,v] of m) n+=v; n+=s.size} return n; })()
