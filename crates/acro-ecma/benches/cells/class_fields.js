class A{#n=0;k=1;inc(){this.#n+=this.k;return this.#n;}}function run(){let s=0;for(let i=0;i<30000;i++){const a=new A();a.inc();s+=a.inc();}return s;}run()
