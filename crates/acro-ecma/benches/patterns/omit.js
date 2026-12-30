(()=>{ let n=0; for(let i=0;i<50000;i++){ const o={id:i,secret:1,name:'x',k:2}; delete o.secret; const c={...o}; n+=c.id+c.k+Object.keys(c).length; } return n; })()
