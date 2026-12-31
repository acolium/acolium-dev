(()=>{ class A{v(){return 1}} class B extends A{v(){return super.v()+1}} class C extends B{v(){return super.v()+1}} const c=new C; let n=0; for(let i=0;i<150000;i++) n+=c.v(); return n; })()
