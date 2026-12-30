(()=>{ let s=0; for(let i=1;i<200000;i++) s+=Math.sqrt(i)*Math.sin(i)/Math.floor(i/3+1)+Math.abs(-i)%7; return s|0; })()
