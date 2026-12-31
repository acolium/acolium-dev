(()=>{ function P(){this.a=1} P.prototype.b=2; const p=new P; let n=0; for(let i=0;i<60000;i++) for(const k in p) if(Object.prototype.hasOwnProperty.call(p,k)) n+=p[k]; return n; })()
