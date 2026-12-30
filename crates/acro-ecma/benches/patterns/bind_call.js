(()=>{ function f(a,b){return this.k+a+b} const o={k:1}, g=f.bind(o,2); let n=0; for(let i=0;i<150000;i++) n+=g(i)+f.call(o,1,2)+f.apply(o,[1,2]); return n; })()
