(()=>{ const w=['apple','pear','fig','plum','kiwi','lime','date']; let r; for(let j=0;j<200;j++){r={}; for(let i=0;i<500;i++){const k=w[i%7]; r[k]=(r[k]||0)+1}} return r.fig; })()
