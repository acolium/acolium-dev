function f(a,b){return this.k+a+b;}function run(){const g=f.bind({k:1},2);let s=0;for(let i=0;i<60000;i++)s+=g(i)+f.call({k:2},1,2)+f.apply({k:3},[1,2]);return s;}run()
