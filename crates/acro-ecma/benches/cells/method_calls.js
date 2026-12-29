class A{f(x){return x+1;}}class B extends A{f(x){return super.f(x)+1;}}function run(){const b=new B();let s=0;for(let i=0;i<100000;i++)s=b.f(s)%1000;return s;}run()
