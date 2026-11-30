// Independent isotropic cantilever reference using MFEM standard elasticity assembly.
// Independent MFEM field output; external benchmark only; MFEM is not linked into the Rust application.
#include "mfem.hpp"
#include <fstream>
#include <iomanip>
#include <iostream>
#include <vector>
#include <cmath>
struct C {int node,axis;double value;};
struct F {int node;double value[3];};
int main(int argc,char**argv){
    if(argc!=4)return 2;std::ifstream in(argv[1]);int nv,ne,nc,nf;if(!(in>>nv>>ne>>nc>>nf)||nv<4||ne<1||nc<0||nf<0)return 2;
    mfem::Mesh mesh(3,nv,ne);for(int i=0;i<nv;i++){double x,y,z;in>>x>>y>>z;mesh.AddVertex(x,y,z);}for(int i=0;i<ne;i++){int v[8];for(int &n:v)in>>n;mesh.AddHex(v,1);}mesh.FinalizeTopology();mesh.Finalize(true,true);
    std::vector<C> cs(nc);for(auto &c:cs)in>>c.node>>c.axis>>c.value;std::vector<F> fs(nf);for(auto &f:fs)in>>f.node>>f.value[0]>>f.value[1]>>f.value[2];if(!in)return 2;
    mfem::H1_FECollection fec(1,3);mfem::FiniteElementSpace space(&mesh,&fec,3);mfem::Array<int> essential,vdofs;
    mfem::GridFunction u(&space);u=0.0;for(const auto &c:cs){space.GetVertexVDofs(c.node,vdofs);if(vdofs.Size()!=3||c.axis<0||c.axis>2)return 2;essential.Append(vdofs[c.axis]);u[vdofs[c.axis]]=c.value;}essential.Sort();essential.Unique();
    mfem::LinearForm load(&space);load=0.0;for(const auto &f:fs){space.GetVertexVDofs(f.node,vdofs);for(int i=0;i<3;i++)load[vdofs[i]]+=f.value[i];}
    constexpr double elastic_e=2e9, elastic_nu=0.3;
    mfem::ConstantCoefficient lambda_coefficient(elastic_e*elastic_nu/((1+elastic_nu)*(1-2*elastic_nu))),mu_coefficient(elastic_e/(2*(1+elastic_nu)));
    mfem::BilinearForm form(&space);form.AddDomainIntegrator(new mfem::ElasticityIntegrator(lambda_coefficient,mu_coefficient));form.Assemble();
    mfem::SparseMatrix A;mfem::Vector b,x;form.FormLinearSystem(essential,u,load,A,x,b);mfem::GSSmoother pre(A);mfem::CGSolver cg;cg.SetOperator(A);cg.SetPreconditioner(pre);cg.SetRelTol(1e-10);cg.SetAbsTol(0.0);cg.SetMaxIter(20000);cg.SetPrintLevel(0);cg.Mult(b,x);if(!cg.GetConverged())return 1;
    mfem::Vector residual(b.Size());A.Mult(x,residual);residual-=b;const double relative=residual.Norml2()/b.Norml2();form.RecoverFEMSolution(x,load,u);
    std::ofstream displacement(argv[2]);displacement<<std::setprecision(17);for(int n=0;n<nv;n++){space.GetVertexVDofs(n,vdofs);displacement<<u[vdofs[0]]<<" "<<u[vdofs[1]]<<" "<<u[vdofs[2]]<<"\n";}
    // Evaluate MFEM's own physical vector gradient at each requested Gauss point.
    std::ofstream fields(argv[3]); if (!fields) return 2; fields << std::setprecision(17);
    const double q[2]={0.5-0.5/std::sqrt(3.0),0.5+0.5/std::sqrt(3.0)};
    const double E=2e9, nu=0.3, mu=E/(2*(1+nu)), lambda=E*nu/((1+nu)*(1-2*nu));
    for (int e=0;e<ne;e++) {
      auto *T=mesh.GetElementTransformation(e); if (!T) return 2;
      for (double xq:q) for (double yq:q) for (double zq:q) {
        mfem::IntegrationPoint ip; ip.Set3(xq,yq,zq); T->SetIntPoint(&ip);
        mfem::DenseMatrix grad; u.GetVectorGradient(*T,grad);
        if (grad.Height()!=3 || grad.Width()!=3) return 2;
        const double eps[6]={grad(0,0),grad(1,1),grad(2,2),grad(0,1)+grad(1,0),grad(1,2)+grad(2,1),grad(2,0)+grad(0,2)};
        double trace=eps[0]+eps[1]+eps[2];
        for (double v:eps) fields << v << " ";
        for (int k=0;k<6;k++) fields << (k<3 ? lambda*trace+2*mu*eps[k] : mu*eps[k]) << (k==5?'\n':' ');
      }
    }
    if (!fields) return 2;
    std::cout<<std::setprecision(17)<<"{\"fixture\":\"uniform_traction_cantilever_v1_standard_mfem\",\"applied_work_j\":"<<(load*u)<<",\"free_relative_residual\":"<<relative<<",\"iterations\":"<<cg.GetNumIterations()<<"}\n";return relative<=1e-8?0:1;
}
