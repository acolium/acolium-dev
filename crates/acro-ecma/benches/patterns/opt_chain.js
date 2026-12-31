(()=>{ const o=[{a:{b:{c:1}}},{a:null},{},{a:{}}]; let n=0; for(let i=0;i<300000;i++) n+=o[i&3]?.a?.b?.c??2; return n; })()
