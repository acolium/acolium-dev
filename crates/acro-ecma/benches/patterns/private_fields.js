(()=>{ class A{#x=1; #y=2; get x(){return this.#x} inc(){this.#x+=this.#y; return this}} const a=new A; let n=0; for(let i=0;i<150000;i++) n+=a.inc().x; return n; })()
