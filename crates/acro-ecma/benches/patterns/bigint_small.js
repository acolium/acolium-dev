(()=>{ let a=1n; for(let i=0;i<150000;i++) a=(a*3n+7n)%1000003n; return Number(a); })()
